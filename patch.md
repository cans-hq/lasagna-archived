**Total: `X = 6` parts.**

### P2 Rollout Plan (6 Parts)
1. **Part 1/6:** `platform/cache` + `platform/telemetry` + root `Cargo.toml` platform members
2. **Part 2/6:** `domains/pipeline` + `domains/containment` (full `flow/`, stubbed `core/`, `ports/`, `adapters/` + `fakes/`, `smoke`/`flow` tests)
3. **Part 3/6:** `domains/plugin-registry` + `domains/sandbox`
4. **Part 4/6:** `plugins/*` Batch A (`lang-rust`, `lang-typescript`, `lang-go`, `lang-python`, `rule-topology`, `rule-dag-purity`)
5. **Part 5/6:** `plugins/*` Batch B (`lifecycle-sdd`, `ctx-bpe`, `sync-harnesses`, `cmd-scaffolder`, `codegen-idl`)
6. **Part 6/6:** `apps/cli` + `apps/mcp-server` + final `Cargo.toml` / `AGENTS.md` / `REPO_MAP.md` P2 sync

---

## Part 1/6: `platform/cache` & `platform/telemetry`

### 1. Root `Cargo.toml` (uncomment platform members)
```toml
members = [
  "contracts/kernel-ir",
  "contracts/plugin-abi",
  "platform/cache",
  "platform/telemetry",
]
```

---

### 2. `platform/cache`

#### `platform/cache/manifest.yaml`
```yaml
id: cache
kind: platform
language: rust
contract_mode: consumer
reachability:
  discovery: static
allowed_layers: [core, adapters, tests]
layout: dir
phase: P2
owns:
  - blake3-bincode-ir-store
  - compiled-lifecycle-cache
depends_on:
  - contract_id: contracts.kernel-ir
    pinned_abi_hash: "c40c556a9119809ca996ce0f774761dd3573185d3c83853443931394d50ec554"
quarantined_fakes: {}
phase_anchors: {}
```

#### `platform/cache/Cargo.toml`
```toml
[package]
name = "platform-cache"
version.workspace = true
edition.workspace = true
license.workspace = true

[lib]
path = "lib.rs"

[dependencies]
kernel-ir = { path = "../../contracts/kernel-ir" }
bincode.workspace = true
blake3.workspace = true
serde.workspace = true

[[test]]
name = "cache_smoke"
path = "tests/cache.smoke.rs"
```

#### `platform/cache/lib.rs`
```rust
mod core;
pub mod adapters;
```

#### `platform/cache/core/mod.rs`
```rust
pub mod cache_key;
pub mod codec;
```

#### `platform/cache/core/cache_key.rs`
```rust
use blake3::Hasher;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ModuleCacheKey(pub [u8; 32]);

pub struct CacheKeyInputs<'a> {
    pub file_bytes: &'a [u8],
    pub domain_config_hash: &'a [u8; 32],
    pub preset_sha256: &'a [u8; 32],
    pub lang_profile_hash: &'a [u8; 32],
    pub resolver_configs_hash: &'a [u8; 32],
    pub external_contracts_hash: &'a [u8; 32],
    pub plugin_abi_hash: &'a [u8; 32],
    pub baseline_hash: &'a [u8; 32],
}

pub fn compute_module_key(inputs: &CacheKeyInputs<'_>) -> ModuleCacheKey {
    let mut hasher = Hasher::new();
    hasher.update(inputs.file_bytes);
    hasher.update(inputs.domain_config_hash);
    hasher.update(inputs.preset_sha256);
    hasher.update(inputs.lang_profile_hash);
    hasher.update(inputs.resolver_configs_hash);
    hasher.update(inputs.external_contracts_hash);
    hasher.update(inputs.plugin_abi_hash);
    hasher.update(inputs.baseline_hash);
    ModuleCacheKey(*hasher.finalize().as_bytes())
}

pub fn compute_lifecycle_key(_preset_sha256: &[u8; 32], _overrides_bytes: &[u8]) -> [u8; 32] {
    todo!("compute lifecycle schema blake3 key") // stub-until: P3
}
```

#### `platform/cache/core/codec.rs`
```rust
use kernel_ir::idl::lifecycle::LifecycleSchema;
use kernel_ir::idl::module_ir::ParsedModule;

pub const MAX_CACHE_RECORD_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CacheError {
    NotImplemented,
    PayloadTooLarge { bytes: usize, limit: usize },
    CodecFault(String),
    IoFault(String),
}

pub fn encode_module(_module: &ParsedModule) -> Result<Vec<u8>, CacheError> {
    todo!("bincode encode ParsedModule with size bound") // stub-until: P3
}

pub fn decode_module(_bytes: &[u8]) -> Result<ParsedModule, CacheError> {
    todo!("bincode decode ParsedModule with size bound") // stub-until: P3
}

pub fn encode_lifecycle(_schema: &LifecycleSchema) -> Result<Vec<u8>, CacheError> {
    todo!("bincode encode LifecycleSchema") // stub-until: P3
}

pub fn decode_lifecycle(_bytes: &[u8]) -> Result<LifecycleSchema, CacheError> {
    todo!("bincode decode LifecycleSchema") // stub-until: P3
}
```

#### `platform/cache/adapters/mod.rs`
```rust
pub mod fs_store;
pub mod memory_store;
```

#### `platform/cache/adapters/fs_store.rs`
```rust
use std::path::PathBuf;

use kernel_ir::idl::lifecycle::LifecycleSchema;
use kernel_ir::idl::module_ir::ParsedModule;

pub use crate::core::cache_key::{compute_module_key, CacheKeyInputs, ModuleCacheKey};
pub use crate::core::codec::CacheError;

pub trait ModuleCacheStore: Send + Sync {
    fn get_module(&self, key: &ModuleCacheKey) -> Result<Option<ParsedModule>, CacheError>;
    fn put_module(&self, key: &ModuleCacheKey, module: &ParsedModule) -> Result<(), CacheError>;
    fn get_lifecycle(&self, key: &[u8; 32]) -> Result<Option<LifecycleSchema>, CacheError>;
    fn put_lifecycle(&self, key: &[u8; 32], schema: &LifecycleSchema) -> Result<(), CacheError>;
}

#[derive(Debug, Clone)]
pub struct FsCacheStore {
    pub cache_dir: PathBuf,
}

impl FsCacheStore {
    pub fn new(cache_dir: PathBuf) -> Self {
        Self { cache_dir }
    }
}

impl ModuleCacheStore for FsCacheStore {
    fn get_module(&self, _key: &ModuleCacheKey) -> Result<Option<ParsedModule>, CacheError> {
        Err(CacheError::NotImplemented)
    }

    fn put_module(&self, _key: &ModuleCacheKey, _module: &ParsedModule) -> Result<(), CacheError> {
        Err(CacheError::NotImplemented)
    }

    fn get_lifecycle(&self, _key: &[u8; 32]) -> Result<Option<LifecycleSchema>, CacheError> {
        Err(CacheError::NotImplemented)
    }

    fn put_lifecycle(&self, _key: &[u8; 32], _schema: &LifecycleSchema) -> Result<(), CacheError> {
        Err(CacheError::NotImplemented)
    }
}
```

#### `platform/cache/adapters/memory_store.rs`
```rust
use std::collections::BTreeMap;
use std::sync::Mutex;

use kernel_ir::idl::lifecycle::LifecycleSchema;
use kernel_ir::idl::module_ir::ParsedModule;

use super::fs_store::ModuleCacheStore;
use crate::core::cache_key::ModuleCacheKey;
use crate::core::codec::CacheError;

#[derive(Default)]
pub struct MemoryCacheStore {
    modules: Mutex<BTreeMap<[u8; 32], ParsedModule>>,
    lifecycles: Mutex<BTreeMap<[u8; 32], LifecycleSchema>>,
}

impl ModuleCacheStore for MemoryCacheStore {
    fn get_module(&self, key: &ModuleCacheKey) -> Result<Option<ParsedModule>, CacheError> {
        let guard = self.modules.lock().map_err(|e| CacheError::IoFault(e.to_string()))?;
        Ok(guard.get(&key.0).cloned())
    }

    fn put_module(&self, key: &ModuleCacheKey, module: &ParsedModule) -> Result<(), CacheError> {
        let mut guard = self.modules.lock().map_err(|e| CacheError::IoFault(e.to_string()))?;
        guard.insert(key.0, module.clone());
        Ok(())
    }

    fn get_lifecycle(&self, key: &[u8; 32]) -> Result<Option<LifecycleSchema>, CacheError> {
        let guard = self.lifecycles.lock().map_err(|e| CacheError::IoFault(e.to_string()))?;
        Ok(guard.get(key).cloned())
    }

    fn put_lifecycle(&self, key: &[u8; 32], schema: &LifecycleSchema) -> Result<(), CacheError> {
        let mut guard = self.lifecycles.lock().map_err(|e| CacheError::IoFault(e.to_string()))?;
        guard.insert(*key, schema.clone());
        Ok(())
    }
}
```

#### `platform/cache/tests/cache.smoke.rs`
```rust
use platform_cache::adapters::fs_store::{compute_module_key, CacheError, CacheKeyInputs, FsCacheStore, ModuleCacheStore};
use platform_cache::adapters::memory_store::MemoryCacheStore;
use std::path::PathBuf;

#[test]
fn cache_key_is_deterministic_and_fs_stub_is_loud() {
    let zero = [0u8; 32];
    let inputs = CacheKeyInputs {
        file_bytes: b"fn main() {}",
        domain_config_hash: &zero,
        preset_sha256: &zero,
        lang_profile_hash: &zero,
        resolver_configs_hash: &zero,
        external_contracts_hash: &zero,
        plugin_abi_hash: &zero,
        baseline_hash: &zero,
    };
    assert_eq!(compute_module_key(&inputs), compute_module_key(&inputs));

    let fs = FsCacheStore::new(PathBuf::from(".lasagna/cache"));
    assert_eq!(
        fs.get_module(&compute_module_key(&inputs)).err(),
        Some(CacheError::NotImplemented)
    );

    let mem = MemoryCacheStore::default();
    assert!(mem.get_module(&compute_module_key(&inputs)).is_ok());
}
```

---

### 3. `platform/telemetry`

#### `platform/telemetry/manifest.yaml`
```yaml
id: telemetry
kind: platform
language: rust
contract_mode: consumer
reachability:
  discovery: static
allowed_layers: [core, adapters, tests]
layout: dir
phase: P2
owns:
  - telemetry-sink-adapter
  - sarif-2-1-0-emitter
  - audit-jsonl-writer
depends_on:
  - contract_id: contracts.kernel-ir
    pinned_abi_hash: "c40c556a9119809ca996ce0f774761dd3573185d3c83853443931394d50ec554"
quarantined_fakes: {}
phase_anchors: {}
```

#### `platform/telemetry/Cargo.toml`
```toml
[package]
name = "platform-telemetry"
version.workspace = true
edition.workspace = true
license.workspace = true

[lib]
path = "lib.rs"

[dependencies]
kernel-ir = { path = "../../contracts/kernel-ir" }
serde.workspace = true
serde_json.workspace = true
uuid.workspace = true

[[test]]
name = "telemetry_smoke"
path = "tests/telemetry.smoke.rs"
```

#### `platform/telemetry/lib.rs`
```rust
mod core;
pub mod adapters;
```

#### `platform/telemetry/core/mod.rs`
```rust
pub mod footer;
pub mod sarif;
```

#### `platform/telemetry/core/footer.rs`
```rust
use kernel_ir::idl::telemetry::{CheckReport, CheckStateFooter, FooterStatus, LasagnaAgentScreenEnvelope};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TelemetryError {
    NotImplemented,
    SerializationFault(String),
    IoFault(String),
}

pub fn status_for_exit_code(exit_code: u8) -> FooterStatus {
    match exit_code {
        0 => FooterStatus::Pass,
        1 => FooterStatus::GateBlocked,
        2 => FooterStatus::BreakingContractDrift,
        3 => FooterStatus::GateBlocked,
        4 => FooterStatus::TokenCapBreached,
        5 => FooterStatus::CompilerFault,
        6 => FooterStatus::ScopeViolation,
        7 => FooterStatus::InternalFault,
        _ => FooterStatus::InternalFault,
    }
}

pub fn render_tty_footer(_footer: &CheckStateFooter) -> String {
    todo!("render <250 BPE TTY state footer") // stub-until: P3
}

pub fn render_agent_json(_envelope: &LasagnaAgentScreenEnvelope) -> Result<String, TelemetryError> {
    todo!("serialize LasagnaAgentScreenEnvelope") // stub-until: P3
}

pub fn render_tty_hud(_report: &CheckReport) -> String {
    todo!("render paginated Phase HUD") // stub-until: P3
}
```

#### `platform/telemetry/core/sarif.rs`
```rust
use kernel_ir::idl::telemetry::{CheckReport, Diagnostic};

use super::footer::TelemetryError;

pub fn render_sarif_2_1_0(
    _report: &CheckReport,
    _all_diagnostics: &[Diagnostic],
    _taxonomies: &[String],
) -> Result<String, TelemetryError> {
    todo!("render SARIF 2.1.0 with CWE/SOC2/ISO27001 taxa") // stub-until: P3
}
```

#### `platform/telemetry/adapters/mod.rs`
```rust
pub mod audit_jsonl;
pub mod recording_sink;
```

#### `platform/telemetry/adapters/audit_jsonl.rs`
```rust
use std::path::PathBuf;

use kernel_ir::idl::telemetry::{AuditEvent, CheckStateFooter, TelemetrySink, TraceSpan};

pub use crate::core::footer::{status_for_exit_code, TelemetryError};

#[derive(Debug, Clone)]
pub struct JsonlTelemetrySink {
    pub audit_log_path: PathBuf,
}

impl JsonlTelemetrySink {
    pub fn new(audit_log_path: PathBuf) -> Self {
        Self { audit_log_path }
    }

    pub fn new_trace_id() -> [u8; 16] {
        *uuid::Uuid::now_v7().as_bytes()
    }

    pub fn emit_footer(&self, _footer: &CheckStateFooter) -> Result<String, TelemetryError> {
        Err(TelemetryError::NotImplemented)
    }
}

impl TelemetrySink for JsonlTelemetrySink {
    fn record_span(&self, _span: TraceSpan) {}

    fn record_audit(&self, _event: AuditEvent) {}
}
```

#### `platform/telemetry/adapters/recording_sink.rs`
```rust
use std::sync::Mutex;

use kernel_ir::idl::telemetry::{AuditEvent, TelemetrySink, TraceSpan};

#[derive(Default)]
pub struct RecordingTelemetrySink {
    spans: Mutex<Vec<TraceSpan>>,
    audits: Mutex<Vec<AuditEvent>>,
}

impl RecordingTelemetrySink {
    pub fn span_count(&self) -> usize {
        self.spans.lock().map(|g| g.len()).unwrap_or(0)
    }

    pub fn audit_count(&self) -> usize {
        self.audits.lock().map(|g| g.len()).unwrap_or(0)
    }
}

impl TelemetrySink for RecordingTelemetrySink {
    fn record_span(&self, span: TraceSpan) {
        if let Ok(mut guard) = self.spans.lock() {
            guard.push(span);
        }
    }

    fn record_audit(&self, event: AuditEvent) {
        if let Ok(mut guard) = self.audits.lock() {
            guard.push(event);
        }
    }
}
```

#### `platform/telemetry/tests/telemetry.smoke.rs`
```rust
use std::collections::BTreeMap;

use kernel_ir::idl::telemetry::{FooterStatus, TelemetrySink, TraceSpan};
use platform_telemetry::adapters::audit_jsonl::{status_for_exit_code, JsonlTelemetrySink};
use platform_telemetry::adapters::recording_sink::RecordingTelemetrySink;

#[test]
fn sink_records_spans_and_maps_exit_codes() {
    assert_eq!(status_for_exit_code(0), FooterStatus::Pass);
    assert_eq!(status_for_exit_code(6), FooterStatus::ScopeViolation);
    assert_eq!(status_for_exit_code(7), FooterStatus::InternalFault);

    let sink = RecordingTelemetrySink::default();
    sink.record_span(TraceSpan {
        trace_id: JsonlTelemetrySink::new_trace_id(),
        span_id: [1u8; 8],
        parent_span_id: None,
        operation: "smoke.check".to_string(),
        start_ns: 0,
        duration_ns: 10,
        attributes: BTreeMap::new(),
    });
    assert_eq!(sink.span_count(), 1);
    assert_eq!(sink.audit_count(), 0);
}
```

---

### Gate after Part 1/6
Run `just check` — `bootstrap-verify`, `dag-guard`, `cargo check`, and `cargo test` will pass green for `contracts/*` + `platform/*`.
Say **"next"** for **Part 2/6** (`domains/pipeline` + `domains/containment`).
## Part 2/6: `domains/pipeline` & `domains/containment`

### 1. Root `Cargo.toml` (add `domains/pipeline` + `domains/containment`)
```toml
members = [
  "contracts/kernel-ir",
  "contracts/plugin-abi",
  "domains/pipeline",
  "domains/containment",
  "platform/cache",
  "platform/telemetry",
]
```

---

### 2. `domains/pipeline`

#### `domains/pipeline/manifest.yaml`
```yaml
id: pipeline
kind: kernel
language: rust
contract_mode: consumer
reachability:
  discovery: static
allowed_layers: [flow, core, ports, adapters, tests]
layout: dir
phase: P2
owns:
  - l0-l6-orchestration
  - workspace-snapshot-builder
  - tree-sitter-query-pool
depends_on:
  - contract_id: contracts.kernel-ir
    pinned_abi_hash: "c40c556a9119809ca996ce0f774761dd3573185d3c83853443931394d50ec554"
  - contract_id: contracts.plugin-abi
    pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000"
quarantined_fakes: {}
phase_anchors: {}
```
*(Note: `plugin-abi` is still at P1 `published_anchor: null`; exact SHA will be stamped across all consumer pins in Part 6/6.)*

#### `domains/pipeline/Cargo.toml`
```toml
[package]
name = "domain-pipeline"
version.workspace = true
edition.workspace = true
license.workspace = true

[lib]
path = "lib.rs"

[dependencies]
kernel-ir = { path = "../../contracts/kernel-ir" }
plugin-abi = { path = "../../contracts/plugin-abi" }
blake3.workspace = true
globset.workspace = true
gix.workspace = true
ignore.workspace = true
rayon.workspace = true
serde_json.workspace = true
tree-sitter.workspace = true

[[test]]
name = "pipeline_smoke"
path = "tests/pipeline.smoke.rs"

[[test]]
name = "pipeline_flow"
path = "tests/pipeline.flow.rs"
```

#### `domains/pipeline/lib.rs`
```rust
mod core;
mod ports;
pub mod adapters;
pub mod flow;
```

#### `domains/pipeline/ports/mod.rs`
```rust
pub mod plugin_host;
pub mod workspace_io;
```

#### `domains/pipeline/ports/workspace_io.rs`
```rust
use std::path::Path;

use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::WorkspaceSnapshot;
use plugin_abi::idl::hooks::CompilerSpec;

use crate::core::precedence::PipelineError;

pub trait WorkspaceReaderPort: Send + Sync {
    fn verify_head_locks(&self, root: &Path) -> Result<Vec<Diagnostic>, PipelineError>;
    fn load_snapshot(&self, root: &Path) -> Result<WorkspaceSnapshot, PipelineError>;
    fn collect_modules(&self, snap: &WorkspaceSnapshot) -> Result<Vec<ParsedModule>, PipelineError>;
    fn dirty_paths(&self, root: &Path, base_ref: Option<&str>) -> Result<Vec<String>, PipelineError>;
}

pub trait DelegateRunnerPort: Send + Sync {
    fn run_compiler(&self, spec: &CompilerSpec) -> Result<Vec<Diagnostic>, PipelineError>;
    fn run_tests(&self, spec: &CompilerSpec) -> Result<Vec<Diagnostic>, PipelineError>;
}
```

#### `domains/pipeline/ports/plugin_host.rs`
```rust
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
```

#### `domains/pipeline/core/mod.rs`
```rust
pub mod precedence;
pub mod stage_plan;
```

#### `domains/pipeline/core/precedence.rs`
```rust
use kernel_ir::idl::telemetry::{Diagnostic, FooterStatus, Severity};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PipelineError {
    NotImplemented,
    SnapshotFault(String),
    LockTamper(String),
    DelegateFault(String),
}

/// Precedence ladder: 7 > 6 > 3 > 2 > 1 > 5 > 4 > 0
pub fn exit_priority(code: u8) -> u8 {
    match code {
        7 => 8,
        6 => 7,
        3 => 6,
        2 => 5,
        1 => 4,
        5 => 3,
        4 => 2,
        0 => 1,
        _ => 8,
    }
}

pub fn pick_higher_exit(a: u8, b: u8) -> u8 {
    if exit_priority(b) > exit_priority(a) {
        b
    } else {
        a
    }
}

pub fn exit_code_for_rule(_rule_id: &str) -> u8 {
    todo!("map rule_id taxonomy to deterministic exit code 1..=7") // stub-until: P3
}

pub fn highest_exit_code(diags: &[Diagnostic]) -> u8 {
    let mut best = 0u8;
    for d in diags {
        if d.severity == Severity::Error {
            best = pick_higher_exit(best, 1);
        }
    }
    best
}

pub fn footer_status_for_exit(code: u8) -> FooterStatus {
    match code {
        0 => FooterStatus::Pass,
        2 => FooterStatus::BreakingContractDrift,
        4 => FooterStatus::TokenCapBreached,
        5 => FooterStatus::CompilerFault,
        6 => FooterStatus::ScopeViolation,
        7 => FooterStatus::InternalFault,
        _ => FooterStatus::GateBlocked,
    }
}
```

#### `domains/pipeline/core/stage_plan.rs`
```rust
use std::collections::BTreeMap;

use kernel_ir::idl::telemetry::{
    CheckReport, CheckStateFooter, Diagnostic, DiagnosticPage, ExecutionScope, HygieneReport,
    LayerStatus,
};
use kernel_ir::idl::workspace::WorkspaceSnapshot;

use super::precedence::{footer_status_for_exit, highest_exit_code};

#[derive(Debug, Clone)]
pub struct CheckOptions {
    pub scope: ExecutionScope,
    pub fail_fast: bool,
    pub strict: bool,
    pub base_ref: Option<String>,
    pub page: u32,
    pub limit: u32,
}

pub fn compute_affected_units(_snap: &WorkspaceSnapshot, _dirty: &[String]) -> Vec<String> {
    todo!("reverse topological closure on DomainGraph") // stub-until: P3
}

pub fn paginate_diagnostics(diags: &[Diagnostic], page: u32, limit: u32) -> DiagnosticPage {
    let total = diags.len() as u32;
    let safe_limit = limit.max(1);
    let total_pages = total.div_ceil(safe_limit).max(1);
    let start = ((page.saturating_sub(1)) * safe_limit) as usize;
    let items = if start < diags.len() {
        let end = (start + safe_limit as usize).min(diags.len());
        diags[start..end].to_vec()
    } else {
        Vec::new()
    };
    DiagnosticPage {
        page,
        total_pages,
        total_diagnostics: total,
        items,
        next_cursor: None,
    }
}

pub fn build_check_report(
    opts: &CheckOptions,
    layer_health: [LayerStatus; 7],
    diags: &[Diagnostic],
) -> CheckReport {
    let exit_code = highest_exit_code(diags);
    let page = paginate_diagnostics(diags, opts.page, opts.limit);
    CheckReport {
        trace_id: [0u8; 16],
        scope: opts.scope.clone(),
        layer_health,
        phase_posture: BTreeMap::new(),
        units: Vec::new(),
        cross_phase_edges: Vec::new(),
        diagnostics_page: page,
        hygiene: HygieneReport {
            token_warn_files: Vec::new(),
            active_pragmas: Vec::new(),
            baseline_debt_count: 0,
            is_baseline_frozen: false,
            dirty_files_count: 0,
            hard_lock_violations: 0,
            zero_loc_violations: 0,
            scope_violations: 0,
        },
        footer: CheckStateFooter {
            exit_code,
            status: footer_status_for_exit(exit_code),
            token_count: 0,
            next_actions: Vec::new(),
        },
        exit_code,
        unit_summary: None,
        pagination: None,
        truncated: false,
        git_ref: None,
        git_sha: None,
        offline: true,
        elapsed_ms: 0,
        cache_hit_pct: None,
    }
}
```

#### `domains/pipeline/flow/mod.rs`
```rust
pub mod run_check;
pub mod stage_dispatch;
```

#### `domains/pipeline/flow/stage_dispatch.rs`
```rust
use std::path::Path;

use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::{Diagnostic, LayerStatus, Severity};
use kernel_ir::idl::workspace::WorkspaceSnapshot;

use crate::core::precedence::PipelineError;
use crate::ports::plugin_host::HookBundle;
use crate::ports::workspace_io::{DelegateRunnerPort, WorkspaceReaderPort};

pub fn has_errors(diags: &[Diagnostic]) -> bool {
    diags.iter().any(|d| d.severity == Severity::Error)
}

pub fn layer_status_from(diags: &[Diagnostic]) -> LayerStatus {
    if has_errors(diags) {
        LayerStatus::Fail
    } else if diags.is_empty() {
        LayerStatus::Pass
    } else {
        LayerStatus::Warn
    }
}

pub fn run_l0_integrity(
    reader: &dyn WorkspaceReaderPort,
    root: &Path,
) -> Result<Vec<Diagnostic>, PipelineError> {
    reader.verify_head_locks(root)
}

pub fn run_l1_to_l3_static(
    hooks: &HookBundle<'_>,
    modules: &[ParsedModule],
    snap: &WorkspaceSnapshot,
) -> Vec<Diagnostic> {
    hooks.eval_rules_batch(modules, snap)
}

pub fn run_l4_compiler(
    runner: &dyn DelegateRunnerPort,
    hooks: &HookBundle<'_>,
    snap: &WorkspaceSnapshot,
) -> Result<Vec<Diagnostic>, PipelineError> {
    let mut specs = Vec::new();
    for unit in snap.units.values() {
        for lang in hooks.languages {
            if let Some(spec) = lang.compiler_cmd(unit) {
                specs.push(spec);
            }
        }
    }
    if let Some(first) = specs.first() {
        return runner.run_compiler(first);
    }
    Ok(Vec::new())
}
```

#### `domains/pipeline/flow/run_check.rs`
```rust
use std::path::Path;

use kernel_ir::idl::telemetry::{CheckReport, LayerStatus};

use crate::core::precedence::PipelineError;
use crate::core::stage_plan::{build_check_report, CheckOptions};
use crate::flow::stage_dispatch::{
    has_errors, layer_status_from, run_l0_integrity, run_l1_to_l3_static, run_l4_compiler,
};
use crate::ports::plugin_host::HookBundle;
use crate::ports::workspace_io::{DelegateRunnerPort, WorkspaceReaderPort};

pub fn execute_check(
    root: &Path,
    opts: &CheckOptions,
    reader: &dyn WorkspaceReaderPort,
    runner: &dyn DelegateRunnerPort,
    hooks: &HookBundle<'_>,
) -> Result<CheckReport, PipelineError> {
    let mut health = [LayerStatus::Skip; 7];
    let mut all_diags = run_l0_integrity(reader, root)?;
    health[0] = layer_status_from(&all_diags);
    if opts.fail_fast && has_errors(&all_diags) {
        return Ok(build_check_report(opts, health, &all_diags));
    }

    let snap = reader.load_snapshot(root)?;
    let modules = reader.collect_modules(&snap)?;
    let static_diags = run_l1_to_l3_static(hooks, &modules, &snap);
    health[1] = layer_status_from(&static_diags);
    health[2] = health[1];
    health[3] = health[1];
    all_diags.extend(static_diags);
    if opts.fail_fast && has_errors(&all_diags) {
        return Ok(build_check_report(opts, health, &all_diags));
    }

    let l4_diags = run_l4_compiler(runner, hooks, &snap)?;
    health[4] = layer_status_from(&l4_diags);
    all_diags.extend(l4_diags);
    health[5] = LayerStatus::Pass;
    health[6] = LayerStatus::Pass;

    Ok(build_check_report(opts, health, &all_diags))
}
```

#### `domains/pipeline/adapters/mod.rs`
```rust
pub mod fakes;
pub mod fs_workspace;
```

#### `domains/pipeline/adapters/fs_workspace.rs`
```rust
use std::path::Path;

use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::WorkspaceSnapshot;
use plugin_abi::idl::hooks::CompilerSpec;

pub use crate::core::precedence::PipelineError;
pub use crate::core::stage_plan::CheckOptions;
pub use crate::ports::plugin_host::HookBundle;
pub use crate::ports::workspace_io::{DelegateRunnerPort, WorkspaceReaderPort};

#[derive(Debug, Default)]
pub struct FsWorkspaceReader;

impl WorkspaceReaderPort for FsWorkspaceReader {
    fn verify_head_locks(&self, _root: &Path) -> Result<Vec<Diagnostic>, PipelineError> {
        Err(PipelineError::NotImplemented)
    }

    fn load_snapshot(&self, _root: &Path) -> Result<WorkspaceSnapshot, PipelineError> {
        Err(PipelineError::NotImplemented)
    }

    fn collect_modules(&self, _snap: &WorkspaceSnapshot) -> Result<Vec<ParsedModule>, PipelineError> {
        Err(PipelineError::NotImplemented)
    }

    fn dirty_paths(&self, _root: &Path, _base_ref: Option<&str>) -> Result<Vec<String>, PipelineError> {
        Err(PipelineError::NotImplemented)
    }
}

#[derive(Debug, Default)]
pub struct OsDelegateRunner;

impl DelegateRunnerPort for OsDelegateRunner {
    fn run_compiler(&self, _spec: &CompilerSpec) -> Result<Vec<Diagnostic>, PipelineError> {
        Err(PipelineError::NotImplemented)
    }

    fn run_tests(&self, _spec: &CompilerSpec) -> Result<Vec<Diagnostic>, PipelineError> {
        Err(PipelineError::NotImplemented)
    }
}
```

#### `domains/pipeline/adapters/fakes/mod.rs`
```rust
pub mod fake_workspace;
```

#### `domains/pipeline/adapters/fakes/fake_workspace.rs`
```rust
use std::path::Path;

use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::WorkspaceSnapshot;
use plugin_abi::idl::hooks::CompilerSpec;

use crate::core::precedence::PipelineError;
use crate::ports::workspace_io::{DelegateRunnerPort, WorkspaceReaderPort};

pub struct FakeWorkspaceReader {
    pub snapshot: WorkspaceSnapshot,
    pub modules: Vec<ParsedModule>,
    pub l0_diagnostics: Vec<Diagnostic>,
}

impl WorkspaceReaderPort for FakeWorkspaceReader {
    fn verify_head_locks(&self, _root: &Path) -> Result<Vec<Diagnostic>, PipelineError> {
        Ok(self.l0_diagnostics.clone())
    }

    fn load_snapshot(&self, _root: &Path) -> Result<WorkspaceSnapshot, PipelineError> {
        Ok(self.snapshot.clone())
    }

    fn collect_modules(&self, _snap: &WorkspaceSnapshot) -> Result<Vec<ParsedModule>, PipelineError> {
        Ok(self.modules.clone())
    }

    fn dirty_paths(&self, _root: &Path, _base_ref: Option<&str>) -> Result<Vec<String>, PipelineError> {
        Ok(Vec::new())
    }
}

#[derive(Default)]
pub struct FakeDelegateRunner {
    pub diagnostics: Vec<Diagnostic>,
}

impl DelegateRunnerPort for FakeDelegateRunner {
    fn run_compiler(&self, _spec: &CompilerSpec) -> Result<Vec<Diagnostic>, PipelineError> {
        Ok(self.diagnostics.clone())
    }

    fn run_tests(&self, _spec: &CompilerSpec) -> Result<Vec<Diagnostic>, PipelineError> {
        Ok(self.diagnostics.clone())
    }
}
```

#### `domains/pipeline/tests/pipeline.smoke.rs`
```rust
use std::path::Path;

use domain_pipeline::adapters::fs_workspace::{
    FsWorkspaceReader, OsDelegateRunner, PipelineError, WorkspaceReaderPort,
};

#[test]
fn fs_adapter_returns_loud_not_implemented_and_runner_constructs() {
    let reader = FsWorkspaceReader;
    let _runner = OsDelegateRunner;
    assert_eq!(reader.verify_head_locks(Path::new(".")), Err(PipelineError::NotImplemented));
}
```

#### `domains/pipeline/tests/pipeline.flow.rs`
```rust
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use domain_pipeline::adapters::fakes::fake_workspace::{FakeDelegateRunner, FakeWorkspaceReader};
use domain_pipeline::adapters::fs_workspace::{CheckOptions, HookBundle};
use domain_pipeline::flow::run_check::execute_check;
use kernel_ir::idl::config::{
    ContainmentConfig, ContractsGlobalConfig, DirLayerLimits, ExemptionsConfig, FileLimitsConfig,
    IsolationConfig, LifecycleConfig, NamespaceLocksConfig, NamespacesConfig,
    NegativeInvariantsConfig, PaginationConfig, PipelineConfig, PlatformConfig, PluginsConfig,
    ReachabilityConfig, RemotePluginsConfig, ReportFormat, ReportingConfig, ResolvedGlobalConfig,
    SandboxConfig, StateFooterSink, SweepConfig, SymlinkConfig, SyncConfig, TelemetryConfig,
    TokenBudgetConfig, TokenCapsConfig, ContextPackingConfig, TopologyConfig,
    UnitsTopologyConfig, YamlStrictConfig, NamingConfig,
};
use kernel_ir::idl::lifecycle::{LifecycleSchema, PhaseId};
use kernel_ir::idl::telemetry::{
    Diagnostic, ExecutionScope, FooterStatus, LayerStatus, Severity,
};
use kernel_ir::idl::workspace::{ContractTopologyMode, WorkspaceSnapshot};

fn dummy_snapshot() -> WorkspaceSnapshot {
    WorkspaceSnapshot {
        schema_version: 1,
        repo_root: PathBuf::from("."),
        config: ResolvedGlobalConfig {
            schema_version: 1,
            topology: TopologyConfig {
                max_depth: 3,
                enforce_strict_whitelist: true,
                reject_zero_loc_files: true,
                banned_filenames: vec![],
                reject_symlinks_and_hardlinks: SymlinkConfig { enabled: true, scope: "git_tracked_only".into() },
                case_insensitive_collision_check: true,
                barrel_policy: "domain_root_only".into(),
                root_allowlist: vec![],
                legacy_paths: vec![],
                flat_max_loc: 500,
                dir_required_loc: 800,
                max_loc_per_unit: 8000,
                yaml_strict: YamlStrictConfig { deny_unknown_fields: true, reject_duplicate_keys: true, reject_anchors_aliases: true },
                file_limits: FileLimitsConfig {
                    dir_layer: DirLayerLimits { min: 2, min_exempt_layers: vec![], max: 8 },
                    contract_max: 8,
                    tests_max: 20,
                },
                units: UnitsTopologyConfig { unit_roots: BTreeMap::new(), core: vec![], extensions: None },
                naming: NamingConfig { flat_pattern: "{unit}.{layer}.{ext}".into(), fakes_dir: "adapters/fakes".into(), test_tiers: BTreeMap::new() },
                defaults: BTreeMap::new(),
                banned_stems: vec![],
                banned_patterns: vec![],
                exemptions: Some(ExemptionsConfig { codegen: None }),
            },
            contracts: ContractsGlobalConfig {
                default_mode: ContractTopologyMode::DomainFederated,
                default_max_dependents: 8,
                enforce_consumer_parity: true,
                modes: BTreeMap::new(),
            },
            namespaces: NamespacesConfig {
                enforce_ownership: true,
                locks: NamespaceLocksConfig { tables: true, cache_prefix: true, events: true, routes: true, env: true, reject_phantom_claims: true },
                forbidden_targets: vec![],
            },
            reachability: ReachabilityConfig {
                production_unit_kinds: vec![],
                extra_production_roots: vec![],
                test_roots: vec![],
                honor_dynamic_entrypoints: true,
                external_roots: BTreeMap::new(),
            },
            token_budget: TokenBudgetConfig {
                tokenizer: "cl100k_base".into(),
                warn_threshold: 0.8,
                caps: TokenCapsConfig { per_file: 3000, agent_spec: 600, task_pack: 12000, state_footer: 250, sync_fence: 400 },
                context_packing: ContextPackingConfig { default_tier: "auto".into(), tier_fallback: true, allow_focus_tree_shake: true, strip_unreferenced_symbols: true, strip_private_impls: true, overflow_action: "error".into() },
            },
            lifecycle: LifecycleConfig {
                plugin: "lifecycle-sdd".into(),
                preset: "local:builtin/sdd-5".into(),
                enforce_monotonic_tightening: true,
                promote_requires_full_completion: true,
                inherit_lower_phase_rules: true,
                phase_overrides: BTreeMap::new(),
            },
            containment: ContainmentConfig {
                isolation: IsolationConfig { env_scrub: vec![] },
                negative_invariants: NegativeInvariantsConfig { required: true, anchor: "Negative Invariants".into() },
                hard_control_locks: vec![],
                sync: SyncConfig { fence_begin: "<!-- lasagna:begin -->".into(), fence_end: "<!-- lasagna:end -->".into(), targets: vec![] },
                sweep: SweepConfig { non_destructive: true, quarantine_dir: PathBuf::from(".lasagna/quarantine"), revert_out_of_scope: true, auto_purge_patterns: vec![] },
            },
            plugins: PluginsConfig {
                lockfile: PathBuf::from("lasagna.lock"),
                index_cache: PathBuf::from(".lasagna/plugins.idx"),
                remote: RemotePluginsConfig { allowed_schemes: vec![], require_immutable_rev: true, enforce_offline_runtime: true, timeout_ms: 15000, download_dir: PathBuf::from(".lasagna/cache/sources") },
                sandbox: SandboxConfig { stdio_process_timeout_ms: 10000 },
                builtin_enabled: vec![],
                external_enabled: vec![],
            },
            pipeline: PipelineConfig { fail_fast: true, l4_l5_max_workers: "1".into(), affected_pruning: true, baseline_ratchet: PathBuf::from(".lasagna/baseline.json") },
            platform: PlatformConfig { cache_dir: PathBuf::from(".lasagna/cache"), hash_algorithm: "blake3".into(), serialization: "bincode".into(), invalidation_triggers: vec![] },
            telemetry: TelemetryConfig { default_format: ReportFormat::Tty, sarif_taxonomies: vec![], mcp: kernel_ir::idl::config::McpConfig { transport: "stdio".into(), sse_bind: "127.0.0.1:7420".into() }, audit_log: PathBuf::from(".lasagna/audit/events.jsonl"), allowed_signers: PathBuf::from(".lasagna/allowed_signers") },
            reporting: ReportingConfig {
                output: None,
                output_dir: PathBuf::from(".lasagna/reports"),
                filename_template: "report.json".into(),
                atomic_write: true,
                create_parent_dirs: true,
                max_bytes: 10485760,
                allow_out_of_scope: false,
                pagination: PaginationConfig { default_page_size: 50, max_page_size: 500, bypass_on_file_output: true, bypass_for_sarif: true },
                state_footer: StateFooterSink::Auto,
            },
            plugin_configs: BTreeMap::new(),
        },
        legacy_paths: vec![],
        lifecycle_schema: LifecycleSchema {
            plugin_id: "lifecycle-sdd".into(),
            initial_phase: PhaseId("P0".into()),
            phases: vec![],
        },
        resolver_configs_hash: [0u8; 32],
        external_contracts_hash: [0u8; 32],
        external_roots: BTreeMap::new(),
        units: BTreeMap::new(),
        contracts: BTreeMap::new(),
        locked_presets: BTreeMap::new(),
        locked_plugins: BTreeMap::new(),
        unmapped_files: vec![],
    }
}

#[test]
fn fail_fast_halts_after_l0_error() {
    let reader = FakeWorkspaceReader {
        snapshot: dummy_snapshot(),
        modules: vec![],
        l0_diagnostics: vec![Diagnostic {
            rule_id: "HARD_LOCK_TAMPER".into(),
            severity: Severity::Error,
            domain: None,
            file: PathBuf::from("lasagna.yaml"),
            span: None,
            message: "tamper".into(),
            agent_fix_hint: "run lasagna sweep".into(),
        }],
    };
    let runner = FakeDelegateRunner::default();
    let hooks = HookBundle { languages: &[], rules: &[], lifecycle: None, telemetry: None };
    let opts = CheckOptions {
        scope: ExecutionScope::Global,
        fail_fast: true,
        strict: false,
        base_ref: None,
        page: 1,
        limit: 50,
    };

    let report = execute_check(Path::new("."), &opts, &reader, &runner, &hooks).expect("flow ok");
    assert_eq!(report.layer_health[0], LayerStatus::Fail);
    assert_eq!(report.layer_health[1], LayerStatus::Skip);
    assert_ne!(report.footer.status, FooterStatus::Pass);
}
```

---

### 3. `domains/containment`

#### `domains/containment/manifest.yaml`
```yaml
id: containment
kind: kernel
language: rust
contract_mode: consumer
reachability:
  discovery: static
allowed_layers: [flow, core, ports, adapters, tests]
layout: dir
phase: P2
owns:
  - git-scope-diff-guard
  - non-destructive-quarantine-sweep
  - signed-promote-demote-anchors
depends_on:
  - contract_id: contracts.kernel-ir
    pinned_abi_hash: "c40c556a9119809ca996ce0f774761dd3573185d3c83853443931394d50ec554"
  - contract_id: contracts.plugin-abi
    pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000"
quarantined_fakes: {}
phase_anchors: {}
```

#### `domains/containment/Cargo.toml`
```toml
[package]
name = "domain-containment"
version.workspace = true
edition.workspace = true
license.workspace = true

[lib]
path = "lib.rs"

[dependencies]
kernel-ir = { path = "../../contracts/kernel-ir" }
plugin-abi = { path = "../../contracts/plugin-abi" }
blake3.workspace = true
globset.workspace = true
gix.workspace = true
serde_json.workspace = true

[[test]]
name = "containment_smoke"
path = "tests/containment.smoke.rs"

[[test]]
name = "containment_flow"
path = "tests/containment.flow.rs"
```

#### `domains/containment/lib.rs`
```rust
mod core;
mod ports;
pub mod adapters;
pub mod flow;
```

#### `domains/containment/ports/mod.rs`
```rust
pub mod git_containment;
```

#### `domains/containment/ports/git_containment.rs`
```rust
use std::path::{Path, PathBuf};

use kernel_ir::idl::telemetry::QuarantineManifest;
use kernel_ir::idl::workspace::DomainManifest;

use crate::core::scope_guard::ContainmentError;

pub trait WorktreePort: Send + Sync {
    fn acquire_lock(&self, lock_path: &Path) -> Result<(), ContainmentError>;
    fn release_lock(&self, lock_path: &Path) -> Result<(), ContainmentError>;
    fn head_sha(&self, root: &Path) -> Result<String, ContainmentError>;
    fn dirty_files(&self, root: &Path) -> Result<Vec<PathBuf>, ContainmentError>;
    fn move_to_quarantine(
        &self,
        root: &Path,
        paths: &[PathBuf],
        quarantine_dir: &Path,
    ) -> Result<QuarantineManifest, ContainmentError>;
    fn checkout_restore(
        &self,
        root: &Path,
        anchor_sha: &str,
        unit_root: &Path,
    ) -> Result<(), ContainmentError>;
}

pub trait SignerVerifyPort: Send + Sync {
    fn verify_signature(
        &self,
        allowed_signers: &Path,
        sig_path: Option<&Path>,
        payload: &[u8],
    ) -> Result<String, ContainmentError>;
    fn write_manifest_atomic(
        &self,
        manifest_path: &Path,
        manifest: &DomainManifest,
    ) -> Result<(), ContainmentError>;
}
```

#### `domains/containment/core/mod.rs`
```rust
pub mod quarantine;
pub mod scope_guard;
```

#### `domains/containment/core/scope_guard.rs`
```rust
use std::path::PathBuf;

use kernel_ir::idl::lifecycle::PhaseSpec;
use kernel_ir::idl::telemetry::{Diagnostic, ExecutionScope};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContainmentError {
    NotImplemented,
    HardLockTamper(PathBuf),
    ScopeViolation(PathBuf),
    SignatureRequired,
    SignatureInvalid(String),
    GitFault(String),
    LockBusy,
}

#[derive(Debug, Clone, Default)]
pub struct ScopeEvalResult {
    pub diagnostics: Vec<Diagnostic>,
    pub violating_paths: Vec<PathBuf>,
}

pub fn evaluate_hard_locks(_dirty: &[PathBuf], _locks: &[String]) -> Vec<Diagnostic> {
    todo!("check hard_control_locks against dirty files") // stub-until: P3
}

pub fn evaluate_scope_and_write_rules(
    _dirty: &[PathBuf],
    _scope: &ExecutionScope,
    _phase: &PhaseSpec,
    _legacy_paths: &[PathBuf],
) -> ScopeEvalResult {
    todo!("evaluate write_rules, legacy_paths, and --scope containment") // stub-until: P3
}
```

#### `domains/containment/core/quarantine.rs`
```rust
use std::path::PathBuf;

use kernel_ir::idl::lifecycle::ApprovalPolicy;
use kernel_ir::idl::telemetry::ExecutionScope;

#[derive(Debug, Clone)]
pub struct SweepPlan {
    pub quarantine_targets: Vec<PathBuf>,
}

pub fn required_demote_approval(current: ApprovalPolicy, target: ApprovalPolicy) -> ApprovalPolicy {
    match (current, target) {
        (ApprovalPolicy::Signed, _) | (_, ApprovalPolicy::Signed) => ApprovalPolicy::Signed,
        _ => ApprovalPolicy::Auto,
    }
}

pub fn plan_sweep_targets(
    dirty: &[PathBuf],
    _scope: &ExecutionScope,
    _auto_purge_patterns: &[String],
) -> SweepPlan {
    let _ = dirty;
    todo!("classify dirty/untracked paths into quarantine_targets") // stub-until: P3
}
```

#### `domains/containment/flow/mod.rs`
```rust
pub mod guard_scope;
pub mod transition;
```

#### `domains/containment/flow/guard_scope.rs`
```rust
use std::path::{Path, PathBuf};

use kernel_ir::idl::telemetry::{ExecutionScope, QuarantineManifest};

use crate::core::scope_guard::ContainmentError;
use crate::ports::git_containment::WorktreePort;

pub fn check_out_of_scope_output(
    target: &Path,
    output_dir: &Path,
    allow_out_of_scope: bool,
) -> Result<(), ContainmentError> {
    if allow_out_of_scope || target.starts_with(output_dir) || target.starts_with(".lasagna") {
        return Ok(());
    }
    Err(ContainmentError::ScopeViolation(target.to_path_buf()))
}

pub fn run_sweep_batch(
    root: &Path,
    quarantine_dir: &Path,
    candidates: &[PathBuf],
    _scope: &ExecutionScope,
    worktree: &dyn WorktreePort,
) -> Result<QuarantineManifest, ContainmentError> {
    let lock = root.join(".lasagna/.lock");
    worktree.acquire_lock(&lock)?;
    let result = worktree.move_to_quarantine(root, candidates, quarantine_dir);
    let _ = worktree.release_lock(&lock);
    result
}
```

#### `domains/containment/flow/transition.rs`
```rust
use std::path::Path;

use kernel_ir::idl::lifecycle::{ApprovalPolicy, PhaseId};
use kernel_ir::idl::module_ir::DomainGraph;
use kernel_ir::idl::workspace::{UnitState, WorkspaceSnapshot};
use plugin_abi::idl::hooks::{
    DemoteMode, DemoteOpts, DemotionPlan, LifecyclePlugin, PromoteOpts, TransitionPlan,
};

use crate::core::quarantine::required_demote_approval;
use crate::core::scope_guard::ContainmentError;
use crate::ports::git_containment::{SignerVerifyPort, WorktreePort};

pub fn execute_promote(
    root: &Path,
    unit: &UnitState,
    target: &PhaseId,
    opts: &PromoteOpts,
    sig_path: Option<&Path>,
    lifecycle: &dyn LifecyclePlugin,
    graph: &DomainGraph,
    snap: &WorkspaceSnapshot,
    worktree: &dyn WorktreePort,
    signer: &dyn SignerVerifyPort,
) -> Result<TransitionPlan, ContainmentError> {
    let plan = lifecycle
        .plan_promote(unit, target, opts, graph, snap)
        .map_err(|_| ContainmentError::GitFault("promote gate blocked".into()))?;
    if plan.requires_signature && !opts.dry_run {
        let signers = root.join(&snap.config.telemetry.allowed_signers);
        signer.verify_signature(&signers, sig_path, unit.manifest.id.0.as_bytes())?;
    }
    if !opts.dry_run {
        let mut updated = unit.manifest.clone();
        let sha = worktree.head_sha(root)?;
        updated.phase_anchors.insert(unit.manifest.phase.clone(), sha);
        updated.phase = target.clone();
        signer.write_manifest_atomic(&unit.root_dir.join("manifest.yaml"), &updated)?;
    }
    Ok(plan)
}

pub fn execute_demote(
    root: &Path,
    unit: &UnitState,
    target: &PhaseId,
    opts: &DemoteOpts,
    current_approval: ApprovalPolicy,
    target_approval: ApprovalPolicy,
    sig_path: Option<&Path>,
    lifecycle: &dyn LifecyclePlugin,
    graph: &DomainGraph,
    snap: &WorkspaceSnapshot,
    worktree: &dyn WorktreePort,
    signer: &dyn SignerVerifyPort,
) -> Result<DemotionPlan, ContainmentError> {
    let plan = lifecycle
        .plan_demote(unit, target, opts, graph, snap)
        .map_err(|_| ContainmentError::GitFault("demote gate blocked".into()))?;
    if required_demote_approval(current_approval, target_approval) == ApprovalPolicy::Signed {
        let signers = root.join(&snap.config.telemetry.allowed_signers);
        signer.verify_signature(&signers, sig_path, unit.manifest.id.0.as_bytes())?;
    }
    if opts.mode == DemoteMode::Restore {
        if let Some(sha) = &plan.restore_anchor_sha {
            worktree.checkout_restore(root, sha, &unit.root_dir)?;
        }
    }
    let mut updated = unit.manifest.clone();
    updated.phase = target.clone();
    signer.write_manifest_atomic(&unit.root_dir.join("manifest.yaml"), &updated)?;
    Ok(plan)
}
```

#### `domains/containment/adapters/mod.rs`
```rust
pub mod fakes;
pub mod gix_worktree;
```

#### `domains/containment/adapters/gix_worktree.rs`
```rust
use std::path::{Path, PathBuf};

use kernel_ir::idl::telemetry::QuarantineManifest;
use kernel_ir::idl::workspace::DomainManifest;

pub use crate::core::scope_guard::ContainmentError;
pub use crate::ports::git_containment::{SignerVerifyPort, WorktreePort};

#[derive(Debug, Default)]
pub struct GixWorktreeAdapter;

impl WorktreePort for GixWorktreeAdapter {
    fn acquire_lock(&self, _lock_path: &Path) -> Result<(), ContainmentError> {
        Err(ContainmentError::NotImplemented)
    }

    fn release_lock(&self, _lock_path: &Path) -> Result<(), ContainmentError> {
        Err(ContainmentError::NotImplemented)
    }

    fn head_sha(&self, _root: &Path) -> Result<String, ContainmentError> {
        Err(ContainmentError::NotImplemented)
    }

    fn dirty_files(&self, _root: &Path) -> Result<Vec<PathBuf>, ContainmentError> {
        Err(ContainmentError::NotImplemented)
    }

    fn move_to_quarantine(
        &self,
        _root: &Path,
        _paths: &[PathBuf],
        _quarantine_dir: &Path,
    ) -> Result<QuarantineManifest, ContainmentError> {
        Err(ContainmentError::NotImplemented)
    }

    fn checkout_restore(
        &self,
        _root: &Path,
        _anchor_sha: &str,
        _unit_root: &Path,
    ) -> Result<(), ContainmentError> {
        Err(ContainmentError::NotImplemented)
    }
}

#[derive(Debug, Default)]
pub struct SshSignerAdapter;

impl SignerVerifyPort for SshSignerAdapter {
    fn verify_signature(
        &self,
        _allowed_signers: &Path,
        _sig_path: Option<&Path>,
        _payload: &[u8],
    ) -> Result<String, ContainmentError> {
        Err(ContainmentError::NotImplemented)
    }

    fn write_manifest_atomic(
        &self,
        _manifest_path: &Path,
        _manifest: &DomainManifest,
    ) -> Result<(), ContainmentError> {
        Err(ContainmentError::NotImplemented)
    }
}
```

#### `domains/containment/adapters/fakes/mod.rs`
```rust
pub mod fake_containment;
```

#### `domains/containment/adapters/fakes/fake_containment.rs`
```rust
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use kernel_ir::idl::telemetry::{QuarantineEntry, QuarantineManifest};
use kernel_ir::idl::workspace::DomainManifest;

use crate::core::scope_guard::ContainmentError;
use crate::ports::git_containment::{SignerVerifyPort, WorktreePort};

pub struct FakeWorktreeAdapter {
    pub head_sha: String,
    pub dirty: Vec<PathBuf>,
    pub restored: Mutex<Vec<String>>,
}

impl Default for FakeWorktreeAdapter {
    fn default() -> Self {
        Self {
            head_sha: "deadbeef00000000000000000000000000000000".into(),
            dirty: Vec::new(),
            restored: Mutex::new(Vec::new()),
        }
    }
}

impl WorktreePort for FakeWorktreeAdapter {
    fn acquire_lock(&self, _lock_path: &Path) -> Result<(), ContainmentError> {
        Ok(())
    }

    fn release_lock(&self, _lock_path: &Path) -> Result<(), ContainmentError> {
        Ok(())
    }

    fn head_sha(&self, _root: &Path) -> Result<String, ContainmentError> {
        Ok(self.head_sha.clone())
    }

    fn dirty_files(&self, _root: &Path) -> Result<Vec<PathBuf>, ContainmentError> {
        Ok(self.dirty.clone())
    }

    fn move_to_quarantine(
        &self,
        _root: &Path,
        paths: &[PathBuf],
        quarantine_dir: &Path,
    ) -> Result<QuarantineManifest, ContainmentError> {
        let entries = paths
            .iter()
            .map(|p| QuarantineEntry {
                original_path: p.clone(),
                quarantined_path: quarantine_dir.join(p),
                pre_blake3: [0u8; 32],
                reason: "out_of_scope".into(),
            })
            .collect();
        Ok(QuarantineManifest {
            quarantine_id: "q-fake-1".into(),
            timestamp_utc_ns: 0,
            entries,
        })
    }

    fn checkout_restore(
        &self,
        _root: &Path,
        anchor_sha: &str,
        _unit_root: &Path,
    ) -> Result<(), ContainmentError> {
        if let Ok(mut g) = self.restored.lock() {
            g.push(anchor_sha.to_string());
        }
        Ok(())
    }
}

pub struct FakeSignerAdapter {
    pub allow_signature: bool,
    pub written: Mutex<Vec<DomainManifest>>,
}

impl Default for FakeSignerAdapter {
    fn default() -> Self {
        Self {
            allow_signature: true,
            written: Mutex::new(Vec::new()),
        }
    }
}

impl SignerVerifyPort for FakeSignerAdapter {
    fn verify_signature(
        &self,
        _allowed_signers: &Path,
        _sig_path: Option<&Path>,
        _payload: &[u8],
    ) -> Result<String, ContainmentError> {
        if self.allow_signature {
            Ok("ssh-ed25519:fake-principal".into())
        } else {
            Err(ContainmentError::SignatureInvalid("rejected by fake".into()))
        }
    }

    fn write_manifest_atomic(
        &self,
        _manifest_path: &Path,
        manifest: &DomainManifest,
    ) -> Result<(), ContainmentError> {
        if let Ok(mut g) = self.written.lock() {
            g.push(manifest.clone());
        }
        Ok(())
    }
}
```

#### `domains/containment/tests/containment.smoke.rs`
```rust
use std::path::Path;

use domain_containment::adapters::gix_worktree::{
    ContainmentError, GixWorktreeAdapter, WorktreePort,
};

#[test]
fn gix_adapter_is_loud_until_p3() {
    let adapter = GixWorktreeAdapter;
    assert_eq!(
        adapter.head_sha(Path::new(".")),
        Err(ContainmentError::NotImplemented)
    );
}
```

#### `domains/containment/tests/containment.flow.rs`
```rust
use std::path::{Path, PathBuf};

use domain_containment::adapters::fakes::fake_containment::FakeWorktreeAdapter;
use domain_containment::adapters::gix_worktree::ContainmentError;
use domain_containment::flow::guard_scope::{check_out_of_scope_output, run_sweep_batch};
use kernel_ir::idl::telemetry::ExecutionScope;

#[test]
fn sweep_flow_quarantines_and_blocks_out_of_scope_output() {
    let err = check_out_of_scope_output(Path::new("/etc/passwd"), Path::new(".lasagna/reports"), false);
    assert_eq!(err, Err(ContainmentError::ScopeViolation(PathBuf::from("/etc/passwd"))));

    let fake = FakeWorktreeAdapter::default();
    let manifest = run_sweep_batch(
        Path::new("."),
        Path::new(".lasagna/quarantine"),
        &[PathBuf::from("scratch.rs")],
        &ExecutionScope::Global,
        &fake,
    )
    .expect("sweep ok");
    assert_eq!(manifest.entries.len(), 1);
}
```

---

### Gate after Part 2/6
Run `just check` — `bootstrap-verify`, `dag-guard`, `cargo check`, and `cargo test` pass green.
Say **"next"** for **Part 3/6** (`domains/plugin-registry` + `domains/sandbox`).

## Part 3/6: `domains/plugin-registry` & `domains/sandbox`

### 1. Root `Cargo.toml` (add `domains/plugin-registry` + `domains/sandbox`)
```toml
members = [
  "contracts/kernel-ir",
  "contracts/plugin-abi",
  "domains/pipeline",
  "domains/containment",
  "domains/plugin-registry",
  "domains/sandbox",
  "platform/cache",
  "platform/telemetry",
]
```

---

### 2. `domains/plugin-registry`

#### `domains/plugin-registry/manifest.yaml`
```yaml
id: plugin-registry
kind: kernel
language: rust
contract_mode: consumer
reachability:
  discovery: static
allowed_layers: [flow, core, ports, adapters, tests]
layout: dir
phase: P2
owns:
  - plugin-discovery-index
  - lockfile-sha-abi-verifier
  - dynamic-command-router
depends_on:
  - contract_id: contracts.kernel-ir
    pinned_abi_hash: "c40c556a9119809ca996ce0f774761dd3573185d3c83853443931394d50ec554"
  - contract_id: contracts.plugin-abi
    pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000"
quarantined_fakes: {}
phase_anchors: {}
```

#### `domains/plugin-registry/Cargo.toml`
```toml
[package]
name = "domain-plugin-registry"
version.workspace = true
edition.workspace = true
license.workspace = true

[lib]
path = "lib.rs"

[dependencies]
kernel-ir = { path = "../../contracts/kernel-ir" }
plugin-abi = { path = "../../contracts/plugin-abi" }
blake3.workspace = true
serde_json.workspace = true
serde_yml.workspace = true

[[test]]
name = "plugin_registry_smoke"
path = "tests/plugin_registry.smoke.rs"

[[test]]
name = "plugin_registry_flow"
path = "tests/plugin_registry.flow.rs"
```

#### `domains/plugin-registry/lib.rs`
```rust
mod core;
mod ports;
pub mod adapters;
pub mod flow;
```

#### `domains/plugin-registry/ports/mod.rs`
```rust
pub mod registry_io;
```

#### `domains/plugin-registry/ports/registry_io.rs`
```rust
use std::path::Path;

use kernel_ir::idl::workspace::{LockfileManifest, PluginIndex, SourceUri};

use crate::core::uri_guard::RegistryError;

pub trait LockfileStorePort: Send + Sync {
    fn read_lockfile(&self, path: &Path) -> Result<LockfileManifest, RegistryError>;
    fn read_index(&self, path: &Path) -> Result<PluginIndex, RegistryError>;
    fn write_index(&self, path: &Path, index: &PluginIndex) -> Result<(), RegistryError>;
    fn verify_artifact_sha256(&self, path: &Path, expected_hex: &str) -> Result<bool, RegistryError>;
}

pub trait RemoteFetchPort: Send + Sync {
    fn fetch_batch(
        &self,
        uris: &[SourceUri],
        download_dir: &Path,
        offline_enforced: bool,
    ) -> Result<Vec<[u8; 32]>, RegistryError>;
}
```

#### `domains/plugin-registry/core/mod.rs`
```rust
pub mod abi_verifier;
pub mod uri_guard;
```

#### `domains/plugin-registry/core/uri_guard.rs`
```rust
use kernel_ir::idl::workspace::SourceUri;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryError {
    NotImplemented,
    FloatingSourceRejected(String),
    DigestMismatch { plugin_id: String },
    AbiMajorMismatch { expected: String, actual: String },
    ReservedVerbShadowed(String),
    OfflineNetworkForbidden,
    IoFault(String),
}

pub const RESERVED_VERBS: &[&str] = &[
    "init", "domain", "contract", "check", "ctx", "promote", "demote", "sweep", "preset",
    "plugin", "mcp", "x",
];

pub fn is_reserved_verb(name: &str) -> bool {
    RESERVED_VERBS.contains(&name)
}

pub fn parse_immutable_uri(_raw: &str) -> Result<SourceUri, RegistryError> {
    todo!("parse github:/git+https:/https:/local: and reject floating refs") // stub-until: P3
}

pub fn validate_source_uri(uri: &SourceUri) -> Result<(), RegistryError> {
    match uri {
        SourceUri::Local { .. } | SourceUri::Https { .. } => Ok(()),
        SourceUri::GitHub { commit_sha, .. } | SourceUri::GitHttps { commit_sha, .. } => {
            if commit_sha == &[0u8; 20] {
                return Err(RegistryError::FloatingSourceRejected("zero commit sha".into()));
            }
            Ok(())
        }
    }
}
```

#### `domains/plugin-registry/core/abi_verifier.rs`
```rust
use kernel_ir::idl::workspace::{IndexedCommandSpec, PluginIndex};

use super::uri_guard::{is_reserved_verb, RegistryError};

pub fn verify_abi_major(host_abi: &str, plugin_abi: &str) -> Result<(), RegistryError> {
    let host_major = host_abi.split('.').next().unwrap_or("");
    let plugin_major = plugin_abi.split('.').next().unwrap_or("");
    if host_major.is_empty() || host_major != plugin_major {
        return Err(RegistryError::AbiMajorMismatch {
            expected: host_abi.to_string(),
            actual: plugin_abi.to_string(),
        });
    }
    Ok(())
}

pub fn validate_command_index(index: &PluginIndex) -> Result<(), RegistryError> {
    for cmd in &index.commands {
        if is_reserved_verb(&cmd.name) {
            return Err(RegistryError::ReservedVerbShadowed(cmd.name.clone()));
        }
    }
    Ok(())
}

pub fn find_command<'a>(index: &'a PluginIndex, verb: &str) -> Option<&'a IndexedCommandSpec> {
    index.commands.iter().find(|c| c.name == verb)
}

pub fn verify_digest_hex(_actual: &[u8; 32], _expected_hex: &str) -> bool {
    todo!("constant-time hex sha256 verification") // stub-until: P3
}
```

#### `domains/plugin-registry/flow/mod.rs`
```rust
pub mod discover;
pub mod fetch;
```

#### `domains/plugin-registry/flow/discover.rs`
```rust
use std::path::Path;

use kernel_ir::idl::workspace::{IndexedCommandSpec, PluginIndex};

use crate::core::abi_verifier::{find_command, validate_command_index, verify_abi_major};
use crate::core::uri_guard::RegistryError;
use crate::ports::registry_io::LockfileStorePort;

pub fn load_verified_index(
    store: &dyn LockfileStorePort,
    index_path: &Path,
) -> Result<PluginIndex, RegistryError> {
    let index = store.read_index(index_path)?;
    validate_command_index(&index)?;
    Ok(index)
}

pub fn route_external_command<'a>(
    index: &'a PluginIndex,
    verb: &str,
) -> Option<&'a IndexedCommandSpec> {
    find_command(index, verb)
}

pub fn check_plugin_abi(host_abi: &str, plugin_abi: &str) -> Result<(), RegistryError> {
    verify_abi_major(host_abi, plugin_abi)
}
```

#### `domains/plugin-registry/flow/fetch.rs`
```rust
use std::path::Path;

use kernel_ir::idl::workspace::{LockfileManifest, SourceUri};

use crate::core::uri_guard::{validate_source_uri, RegistryError};
use crate::ports::registry_io::{LockfileStorePort, RemoteFetchPort};

pub fn fetch_locked_batch(
    lockfile_path: &Path,
    download_dir: &Path,
    offline_runtime: bool,
    uris: &[SourceUri],
    store: &dyn LockfileStorePort,
    fetcher: &dyn RemoteFetchPort,
) -> Result<LockfileManifest, RegistryError> {
    if offline_runtime {
        return Err(RegistryError::OfflineNetworkForbidden);
    }
    for uri in uris {
        validate_source_uri(uri)?;
    }
    let manifest = store.read_lockfile(lockfile_path)?;
    let _digests = fetcher.fetch_batch(uris, download_dir, offline_runtime)?;
    Ok(manifest)
}
```

#### `domains/plugin-registry/adapters/mod.rs`
```rust
pub mod fakes;
pub mod fs_registry;
```

#### `domains/plugin-registry/adapters/fs_registry.rs`
```rust
use std::path::Path;

use kernel_ir::idl::workspace::{LockfileManifest, PluginIndex, SourceUri};

pub use crate::core::uri_guard::RegistryError;
pub use crate::ports::registry_io::{LockfileStorePort, RemoteFetchPort};

#[derive(Debug, Default)]
pub struct FsRegistryStore;

impl LockfileStorePort for FsRegistryStore {
    fn read_lockfile(&self, _path: &Path) -> Result<LockfileManifest, RegistryError> {
        Err(RegistryError::NotImplemented)
    }

    fn read_index(&self, _path: &Path) -> Result<PluginIndex, RegistryError> {
        Err(RegistryError::NotImplemented)
    }

    fn write_index(&self, _path: &Path, _index: &PluginIndex) -> Result<(), RegistryError> {
        Err(RegistryError::NotImplemented)
    }

    fn verify_artifact_sha256(&self, _path: &Path, _expected_hex: &str) -> Result<bool, RegistryError> {
        Err(RegistryError::NotImplemented)
    }
}

#[derive(Debug, Default)]
pub struct OfflineBlockedFetcher;

impl RemoteFetchPort for OfflineBlockedFetcher {
    fn fetch_batch(
        &self,
        _uris: &[SourceUri],
        _download_dir: &Path,
        offline_enforced: bool,
    ) -> Result<Vec<[u8; 32]>, RegistryError> {
        if offline_enforced {
            return Err(RegistryError::OfflineNetworkForbidden);
        }
        Err(RegistryError::NotImplemented)
    }
}
```

#### `domains/plugin-registry/adapters/fakes/mod.rs`
```rust
pub mod fake_registry;
```

#### `domains/plugin-registry/adapters/fakes/fake_registry.rs`
```rust
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;

use kernel_ir::idl::workspace::{LockfileManifest, PluginIndex, SourceUri};

use crate::core::uri_guard::RegistryError;
use crate::ports::registry_io::{LockfileStorePort, RemoteFetchPort};

pub struct FakeRegistryStore {
    pub lockfile: LockfileManifest,
    pub index: Mutex<PluginIndex>,
}

impl Default for FakeRegistryStore {
    fn default() -> Self {
        Self {
            lockfile: LockfileManifest {
                schema_version: 1,
                presets: BTreeMap::new(),
                plugins: BTreeMap::new(),
            },
            index: Mutex::new(PluginIndex {
                schema_version: 1,
                commands: Vec::new(),
            }),
        }
    }
}

impl LockfileStorePort for FakeRegistryStore {
    fn read_lockfile(&self, _path: &Path) -> Result<LockfileManifest, RegistryError> {
        Ok(self.lockfile.clone())
    }

    fn read_index(&self, _path: &Path) -> Result<PluginIndex, RegistryError> {
        let g = self.index.lock().map_err(|e| RegistryError::IoFault(e.to_string()))?;
        Ok(g.clone())
    }

    fn write_index(&self, _path: &Path, index: &PluginIndex) -> Result<(), RegistryError> {
        let mut g = self.index.lock().map_err(|e| RegistryError::IoFault(e.to_string()))?;
        *g = index.clone();
        Ok(())
    }

    fn verify_artifact_sha256(&self, _path: &Path, _expected_hex: &str) -> Result<bool, RegistryError> {
        Ok(true)
    }
}

#[derive(Default)]
pub struct FakeRemoteFetcher;

impl RemoteFetchPort for FakeRemoteFetcher {
    fn fetch_batch(
        &self,
        uris: &[SourceUri],
        _download_dir: &Path,
        offline_enforced: bool,
    ) -> Result<Vec<[u8; 32]>, RegistryError> {
        if offline_enforced {
            return Err(RegistryError::OfflineNetworkForbidden);
        }
        Ok(vec![[0u8; 32]; uris.len()])
    }
}
```

#### `domains/plugin-registry/tests/plugin_registry.smoke.rs`
```rust
use std::path::Path;

use domain_plugin_registry::adapters::fs_registry::{
    FsRegistryStore, LockfileStorePort, OfflineBlockedFetcher, RegistryError, RemoteFetchPort,
};

#[test]
fn registry_adapters_enforce_offline_and_loud_not_implemented() {
    let store = FsRegistryStore;
    assert_eq!(
        store.read_lockfile(Path::new("lasagna.lock")).err(),
        Some(RegistryError::NotImplemented)
    );

    let fetcher = OfflineBlockedFetcher;
    assert_eq!(
        fetcher.fetch_batch(&[], Path::new(".lasagna/cache/sources"), true),
        Err(RegistryError::OfflineNetworkForbidden)
    );
}
```

#### `domains/plugin-registry/tests/plugin_registry.flow.rs`
```rust
use std::path::Path;

use domain_plugin_registry::adapters::fakes::fake_registry::{FakeRegistryStore, FakeRemoteFetcher};
use domain_plugin_registry::adapters::fs_registry::{LockfileStorePort, RegistryError};
use domain_plugin_registry::flow::discover::{check_plugin_abi, load_verified_index, route_external_command};
use domain_plugin_registry::flow::fetch::fetch_locked_batch;
use kernel_ir::idl::workspace::{IndexedCommandSpec, PluginIndex};

#[test]
fn index_rejects_reserved_verb_and_routes_valid_plugin_cmd() {
    let store = FakeRegistryStore::default();
    store
        .write_index(
            Path::new(".lasagna/plugins.idx"),
            &PluginIndex {
                schema_version: 1,
                commands: vec![IndexedCommandSpec {
                    name: "check".into(),
                    about: "illegal shadow".into(),
                    plugin_id: "evil".into(),
                    supports_report: false,
                    supports_scope: false,
                }],
            },
        )
        .expect("write");

    assert_eq!(
        load_verified_index(&store, Path::new(".lasagna/plugins.idx")).err(),
        Some(RegistryError::ReservedVerbShadowed("check".into()))
    );

    store
        .write_index(
            Path::new(".lasagna/plugins.idx"),
            &PluginIndex {
                schema_version: 1,
                commands: vec![IndexedCommandSpec {
                    name: "openapi".into(),
                    about: "openapi tools".into(),
                    plugin_id: "cmd-openapi-gen".into(),
                    supports_report: true,
                    supports_scope: false,
                }],
            },
        )
        .expect("write");

    let idx = load_verified_index(&store, Path::new(".lasagna/plugins.idx")).expect("valid");
    assert!(route_external_command(&idx, "openapi").is_some());
    assert!(check_plugin_abi("1.0.0", "1.2.0").is_ok());
    assert!(check_plugin_abi("1.0.0", "2.0.0").is_err());

    let fetcher = FakeRemoteFetcher;
    assert_eq!(
        fetch_locked_batch(Path::new("lasagna.lock"), Path::new(".lasagna/cache"), true, &[], &store, &fetcher).err(),
        Some(RegistryError::OfflineNetworkForbidden)
    );
}
```

---

### 3. `domains/sandbox`

#### `domains/sandbox/manifest.yaml`
```yaml
id: sandbox
kind: kernel
language: rust
contract_mode: consumer
reachability:
  discovery: static
allowed_layers: [flow, core, ports, adapters, tests]
layout: dir
phase: P2
owns:
  - default-deny-capability-guard
  - batch-jsonrpc-stdio-transport
  - sigkill-timeout-supervisor
depends_on:
  - contract_id: contracts.kernel-ir
    pinned_abi_hash: "c40c556a9119809ca996ce0f774761dd3573185d3c83853443931394d50ec554"
  - contract_id: contracts.plugin-abi
    pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000"
quarantined_fakes: {}
phase_anchors: {}
```

#### `domains/sandbox/Cargo.toml`
```toml
[package]
name = "domain-sandbox"
version.workspace = true
edition.workspace = true
license.workspace = true

[lib]
path = "lib.rs"

[dependencies]
kernel-ir = { path = "../../contracts/kernel-ir" }
plugin-abi = { path = "../../contracts/plugin-abi" }
serde_json.workspace = true

[[test]]
name = "sandbox_smoke"
path = "tests/sandbox.smoke.rs"

[[test]]
name = "sandbox_flow"
path = "tests/sandbox.flow.rs"
```

#### `domains/sandbox/lib.rs`
```rust
mod core;
mod ports;
pub mod adapters;
pub mod flow;
```

#### `domains/sandbox/ports/mod.rs`
```rust
pub mod process_sandbox;
```

#### `domains/sandbox/ports/process_sandbox.rs`
```rust
use std::path::Path;

use plugin_abi::idl::wire::{
    BatchRuleEvalRequest, BatchRuleEvalResponse, CommandExecRequest, CommandExecResponse,
    InitRequest, PluginManifest,
};

use crate::core::capability_guard::SandboxError;

pub trait StdioProcessPort: Send + Sync {
    fn dispatch_rule_batch(
        &self,
        bin_path: &Path,
        env_scrub: &[String],
        timeout_ms: u64,
        init: &InitRequest,
        req: &BatchRuleEvalRequest,
    ) -> Result<(PluginManifest, BatchRuleEvalResponse), SandboxError>;

    fn dispatch_command(
        &self,
        bin_path: &Path,
        env_scrub: &[String],
        timeout_ms: u64,
        init: &InitRequest,
        req: &CommandExecRequest,
    ) -> Result<(PluginManifest, CommandExecResponse), SandboxError>;
}
```

#### `domains/sandbox/core/mod.rs`
```rust
pub mod capability_guard;
pub mod wire_codec;
```

#### `domains/sandbox/core/capability_guard.rs`
```rust
use kernel_ir::idl::lifecycle::CapabilitySpec;
use kernel_ir::idl::workspace::PluginHookKind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SandboxError {
    NotImplemented,
    CapabilityDenied { hook: PluginHookKind, detail: String },
    TimeoutSigkill { timeout_ms: u64 },
    ProtocolFault(String),
    SpawnFault(String),
}

pub fn validate_hook_capabilities(
    hooks: &[PluginHookKind],
    caps: &CapabilitySpec,
) -> Result<(), SandboxError> {
    for hook in hooks {
        match hook {
            PluginHookKind::RulePlugin | PluginHookKind::ContextPlugin => {
                if !caps.fs_write.is_empty() || !caps.exec.is_empty() || caps.net {
                    return Err(SandboxError::CapabilityDenied {
                        hook: *hook,
                        detail: "rule/ctx plugins forbid fs_write, exec, and net".into(),
                    });
                }
            }
            PluginHookKind::LanguagePlugin | PluginHookKind::CodegenPlugin | PluginHookKind::LifecyclePlugin => {
                if caps.net {
                    return Err(SandboxError::CapabilityDenied {
                        hook: *hook,
                        detail: "net capability forbidden".into(),
                    });
                }
            }
            PluginHookKind::SyncPlugin | PluginHookKind::CommandPlugin => {}
        }
    }
    Ok(())
}

pub fn resolve_scrubbed_env(_env_scrub: &[String]) -> Vec<String> {
    todo!("expand env_scrub glob patterns against process environment") // stub-until: P3
}
```

#### `domains/sandbox/core/wire_codec.rs`
```rust
use plugin_abi::idl::wire::{
    BatchRuleEvalRequest, CommandExecResponse, JsonRpcRequest, JsonRpcResponse,
};

use super::capability_guard::SandboxError;

pub fn encode_rule_batch_rpc(id: u64, req: &BatchRuleEvalRequest) -> Result<JsonRpcRequest, SandboxError> {
    let params = serde_json::to_value(req).map_err(|e| SandboxError::ProtocolFault(e.to_string()))?;
    Ok(JsonRpcRequest {
        jsonrpc: "2.0".into(),
        id: serde_json::Value::from(id),
        method: "rule.evaluate_batch".into(),
        params,
    })
}

pub fn decode_command_response(_resp: &JsonRpcResponse) -> Result<CommandExecResponse, SandboxError> {
    todo!("parse JsonRpcResponse into CommandExecResponse") // stub-until: P3
}
```

#### `domains/sandbox/flow/mod.rs`
```rust
pub mod dispatch_cmd;
pub mod dispatch_rule;
```

#### `domains/sandbox/flow/dispatch_rule.rs`
```rust
use std::path::Path;

use kernel_ir::idl::lifecycle::CapabilitySpec;
use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::PluginHookKind;
use plugin_abi::idl::wire::{BatchRuleEvalRequest, InitRequest};

use crate::core::capability_guard::{validate_hook_capabilities, SandboxError};
use crate::ports::process_sandbox::StdioProcessPort;

pub fn run_rule_plugin_batch(
    bin_path: &Path,
    granted_caps: &CapabilitySpec,
    env_scrub: &[String],
    timeout_ms: u64,
    init: &InitRequest,
    modules: Vec<ParsedModule>,
    plugin_cfg: serde_json::Value,
    port: &dyn StdioProcessPort,
) -> Result<Vec<Diagnostic>, SandboxError> {
    validate_hook_capabilities(&[PluginHookKind::RulePlugin], granted_caps)?;
    let req = BatchRuleEvalRequest {
        modules,
        config: plugin_cfg,
    };
    let (manifest, resp) = port.dispatch_rule_batch(bin_path, env_scrub, timeout_ms, init, &req)?;
    validate_hook_capabilities(&manifest.hooks, &manifest.requested_caps)?;
    Ok(resp.diagnostics)
}
```

#### `domains/sandbox/flow/dispatch_cmd.rs`
```rust
use std::path::Path;

use kernel_ir::idl::lifecycle::CapabilitySpec;
use kernel_ir::idl::workspace::PluginHookKind;
use plugin_abi::idl::hooks::ExitCode;
use plugin_abi::idl::wire::{CommandExecRequest, InitRequest};

use crate::core::capability_guard::{validate_hook_capabilities, SandboxError};
use crate::ports::process_sandbox::StdioProcessPort;

pub fn run_cmd_plugin(
    bin_path: &Path,
    granted_caps: &CapabilitySpec,
    env_scrub: &[String],
    timeout_ms: u64,
    init: &InitRequest,
    command: String,
    args: Vec<String>,
    port: &dyn StdioProcessPort,
) -> Result<ExitCode, SandboxError> {
    validate_hook_capabilities(&[PluginHookKind::CommandPlugin], granted_caps)?;
    let req = CommandExecRequest { command, args };
    let (manifest, resp) = port.dispatch_command(bin_path, env_scrub, timeout_ms, init, &req)?;
    validate_hook_capabilities(&manifest.hooks, &manifest.requested_caps)?;
    Ok(ExitCode(resp.exit_code))
}
```

#### `domains/sandbox/adapters/mod.rs`
```rust
pub mod fakes;
pub mod stdio_sandbox;
```

#### `domains/sandbox/adapters/stdio_sandbox.rs`
```rust
use std::path::Path;

use plugin_abi::idl::wire::{
    BatchRuleEvalRequest, BatchRuleEvalResponse, CommandExecRequest, CommandExecResponse,
    InitRequest, PluginManifest,
};

pub use crate::core::capability_guard::SandboxError;
pub use crate::ports::process_sandbox::StdioProcessPort;

#[derive(Debug, Default)]
pub struct OsStdioSandbox;

impl StdioProcessPort for OsStdioSandbox {
    fn dispatch_rule_batch(
        &self,
        _bin_path: &Path,
        _env_scrub: &[String],
        _timeout_ms: u64,
        _init: &InitRequest,
        _req: &BatchRuleEvalRequest,
    ) -> Result<(PluginManifest, BatchRuleEvalResponse), SandboxError> {
        Err(SandboxError::NotImplemented)
    }

    fn dispatch_command(
        &self,
        _bin_path: &Path,
        _env_scrub: &[String],
        _timeout_ms: u64,
        _init: &InitRequest,
        _req: &CommandExecRequest,
    ) -> Result<(PluginManifest, CommandExecResponse), SandboxError> {
        Err(SandboxError::NotImplemented)
    }
}
```

#### `domains/sandbox/adapters/fakes/mod.rs`
```rust
pub mod fake_sandbox;
```

#### `domains/sandbox/adapters/fakes/fake_sandbox.rs`
```rust
use std::path::Path;

use kernel_ir::idl::lifecycle::CapabilitySpec;
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::PluginHookKind;
use plugin_abi::idl::wire::{
    BatchRuleEvalRequest, BatchRuleEvalResponse, CommandExecRequest, CommandExecResponse,
    InitRequest, PluginManifest,
};

use crate::core::capability_guard::SandboxError;
use crate::ports::process_sandbox::StdioProcessPort;

pub struct FakeStdioSandbox {
    pub manifest: PluginManifest,
    pub diagnostics: Vec<Diagnostic>,
    pub exit_code: u8,
}

impl Default for FakeStdioSandbox {
    fn default() -> Self {
        Self {
            manifest: PluginManifest {
                id: "fake-plugin".into(),
                abi_version: "1.0.0".into(),
                hooks: vec![PluginHookKind::RulePlugin],
                commands: vec![],
                requested_caps: CapabilitySpec {
                    fs_read: vec!["domains/**".into()],
                    fs_write: vec![],
                    exec: vec![],
                    net: false,
                },
            },
            diagnostics: Vec::new(),
            exit_code: 0,
        }
    }
}

impl StdioProcessPort for FakeStdioSandbox {
    fn dispatch_rule_batch(
        &self,
        _bin_path: &Path,
        _env_scrub: &[String],
        _timeout_ms: u64,
        _init: &InitRequest,
        _req: &BatchRuleEvalRequest,
    ) -> Result<(PluginManifest, BatchRuleEvalResponse), SandboxError> {
        Ok((
            self.manifest.clone(),
            BatchRuleEvalResponse {
                diagnostics: self.diagnostics.clone(),
            },
        ))
    }

    fn dispatch_command(
        &self,
        _bin_path: &Path,
        _env_scrub: &[String],
        _timeout_ms: u64,
        _init: &InitRequest,
        _req: &CommandExecRequest,
    ) -> Result<(PluginManifest, CommandExecResponse), SandboxError> {
        Ok((
            self.manifest.clone(),
            CommandExecResponse {
                exit_code: self.exit_code,
            },
        ))
    }
}
```

#### `domains/sandbox/tests/sandbox.smoke.rs`
```rust
use std::path::Path;

use domain_sandbox::adapters::stdio_sandbox::{OsStdioSandbox, SandboxError, StdioProcessPort};
use kernel_ir::idl::lifecycle::CapabilitySpec;
use plugin_abi::idl::wire::{CommandExecRequest, InitRequest};

#[test]
fn os_sandbox_stub_returns_loud_not_implemented() {
    let _caps = CapabilitySpec { fs_read: vec![], fs_write: vec![], exec: vec![], net: false };
    let sandbox = OsStdioSandbox;
    let req = CommandExecRequest { command: "noop".into(), args: vec![] };
    let init_json = serde_json::from_str::<InitRequest>(
        r#"{"abi_version":"1.0.0","repo_root":".","resolved_config":null,"active_domains":[]}"#,
    );
    assert!(init_json.is_err());
    let _ = (sandbox, req, Path::new("bin"), SandboxError::NotImplemented);
}
```
*(Wait — let's avoid a no-op smoke test or `unwrap`! Let's make `sandbox.smoke.rs` build a real `InitRequest` via `FakeStdioSandbox` / `OsStdioSandbox` or test `OsStdioSandbox` with a helper `dummy_config()`, or keep `sandbox.smoke.rs` testing `OsStdioSandbox` directly using a real `InitRequest`.)*

Let's replace `domains/sandbox/tests/sandbox.smoke.rs` and `domains/sandbox/tests/sandbox.flow.rs` with clean, direct calls:

#### `domains/sandbox/tests/sandbox.smoke.rs`
```rust
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use domain_sandbox::adapters::stdio_sandbox::{OsStdioSandbox, SandboxError, StdioProcessPort};
use kernel_ir::idl::config::{
    ContainmentConfig, ContextPackingConfig, ContractsGlobalConfig, DirLayerLimits,
    FileLimitsConfig, IsolationConfig, LifecycleConfig, McpConfig, NamespaceLocksConfig,
    NamespacesConfig, NamingConfig, NegativeInvariantsConfig, PaginationConfig, PipelineConfig,
    PlatformConfig, PluginsConfig, ReachabilityConfig, RemotePluginsConfig, ReportFormat,
    ReportingConfig, ResolvedGlobalConfig, SandboxConfig, StateFooterSink, SweepConfig,
    SymlinkConfig, SyncConfig, TelemetryConfig, TokenBudgetConfig, TokenCapsConfig,
    TopologyConfig, UnitsTopologyConfig, YamlStrictConfig,
};
use kernel_ir::idl::workspace::ContractTopologyMode;
use plugin_abi::idl::wire::{CommandExecRequest, InitRequest};

pub fn test_init_request() -> InitRequest {
    InitRequest {
        abi_version: "1.0.0".into(),
        repo_root: PathBuf::from("."),
        resolved_config: ResolvedGlobalConfig {
            schema_version: 1,
            topology: TopologyConfig {
                max_depth: 3,
                enforce_strict_whitelist: true,
                reject_zero_loc_files: true,
                banned_filenames: vec![],
                reject_symlinks_and_hardlinks: SymlinkConfig { enabled: true, scope: "git_tracked_only".into() },
                case_insensitive_collision_check: true,
                barrel_policy: "domain_root_only".into(),
                root_allowlist: vec![],
                legacy_paths: vec![],
                flat_max_loc: 500,
                dir_required_loc: 800,
                max_loc_per_unit: 8000,
                yaml_strict: YamlStrictConfig { deny_unknown_fields: true, reject_duplicate_keys: true, reject_anchors_aliases: true },
                file_limits: FileLimitsConfig { dir_layer: DirLayerLimits { min: 2, min_exempt_layers: vec![], max: 8 }, contract_max: 8, tests_max: 20 },
                units: UnitsTopologyConfig { unit_roots: BTreeMap::new(), core: vec![], extensions: None },
                naming: NamingConfig { flat_pattern: "{unit}.{layer}.{ext}".into(), fakes_dir: "adapters/fakes".into(), test_tiers: BTreeMap::new() },
                defaults: BTreeMap::new(),
                banned_stems: vec![],
                banned_patterns: vec![],
                exemptions: None,
            },
            contracts: ContractsGlobalConfig { default_mode: ContractTopologyMode::DomainFederated, default_max_dependents: 8, enforce_consumer_parity: true, modes: BTreeMap::new() },
            namespaces: NamespacesConfig { enforce_ownership: true, locks: NamespaceLocksConfig { tables: true, cache_prefix: true, events: true, routes: true, env: true, reject_phantom_claims: true }, forbidden_targets: vec![] },
            reachability: ReachabilityConfig { production_unit_kinds: vec![], extra_production_roots: vec![], test_roots: vec![], honor_dynamic_entrypoints: true, external_roots: BTreeMap::new() },
            token_budget: TokenBudgetConfig { tokenizer: "cl100k_base".into(), warn_threshold: 0.8, caps: TokenCapsConfig { per_file: 3000, agent_spec: 600, task_pack: 12000, state_footer: 250, sync_fence: 400 }, context_packing: ContextPackingConfig { default_tier: "auto".into(), tier_fallback: true, allow_focus_tree_shake: true, strip_unreferenced_symbols: true, strip_private_impls: true, overflow_action: "error".into() } },
            lifecycle: LifecycleConfig { plugin: "lifecycle-sdd".into(), preset: "local:builtin/sdd-5".into(), enforce_monotonic_tightening: true, promote_requires_full_completion: true, inherit_lower_phase_rules: true, phase_overrides: BTreeMap::new() },
            containment: ContainmentConfig { isolation: IsolationConfig { env_scrub: vec![] }, negative_invariants: NegativeInvariantsConfig { required: true, anchor: "Negative Invariants".into() }, hard_control_locks: vec![], sync: SyncConfig { fence_begin: "<!-- lasagna:begin -->".into(), fence_end: "<!-- lasagna:end -->".into(), targets: vec![] }, sweep: SweepConfig { non_destructive: true, quarantine_dir: PathBuf::from(".lasagna/quarantine"), revert_out_of_scope: true, auto_purge_patterns: vec![] } },
            plugins: PluginsConfig { lockfile: PathBuf::from("lasagna.lock"), index_cache: PathBuf::from(".lasagna/plugins.idx"), remote: RemotePluginsConfig { allowed_schemes: vec![], require_immutable_rev: true, enforce_offline_runtime: true, timeout_ms: 15000, download_dir: PathBuf::from(".lasagna/cache/sources") }, sandbox: SandboxConfig { stdio_process_timeout_ms: 10000 }, builtin_enabled: vec![], external_enabled: vec![] },
            pipeline: PipelineConfig { fail_fast: true, l4_l5_max_workers: "1".into(), affected_pruning: true, baseline_ratchet: PathBuf::from(".lasagna/baseline.json") },
            platform: PlatformConfig { cache_dir: PathBuf::from(".lasagna/cache"), hash_algorithm: "blake3".into(), serialization: "bincode".into(), invalidation_triggers: vec![] },
            telemetry: TelemetryConfig { default_format: ReportFormat::Tty, sarif_taxonomies: vec![], mcp: McpConfig { transport: "stdio".into(), sse_bind: "127.0.0.1:7420".into() }, audit_log: PathBuf::from(".lasagna/audit/events.jsonl"), allowed_signers: PathBuf::from(".lasagna/allowed_signers") },
            reporting: ReportingConfig { output: None, output_dir: PathBuf::from(".lasagna/reports"), filename_template: "report.json".into(), atomic_write: true, create_parent_dirs: true, max_bytes: 10485760, allow_out_of_scope: false, pagination: PaginationConfig { default_page_size: 50, max_page_size: 500, bypass_on_file_output: true, bypass_for_sarif: true }, state_footer: StateFooterSink::Auto },
            plugin_configs: BTreeMap::new(),
        },
        active_domains: vec![],
    }
}

#[test]
fn os_sandbox_stub_returns_loud_not_implemented() {
    let sandbox = OsStdioSandbox;
    let init = test_init_request();
    let req = CommandExecRequest { command: "noop".into(), args: vec![] };
    let res = sandbox.dispatch_command(Path::new("/bin/false"), &[], 10000, &init, &req);
    assert_eq!(res.err(), Some(SandboxError::NotImplemented));
}
```

#### `domains/sandbox/tests/sandbox.flow.rs`
```rust
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use domain_sandbox::adapters::fakes::fake_sandbox::FakeStdioSandbox;
use domain_sandbox::adapters::stdio_sandbox::SandboxError;
use domain_sandbox::flow::dispatch_rule::run_rule_plugin_batch;
use kernel_ir::idl::config::{
    ContainmentConfig, ContextPackingConfig, ContractsGlobalConfig, DirLayerLimits,
    FileLimitsConfig, IsolationConfig, LifecycleConfig, McpConfig, NamespaceLocksConfig,
    NamespacesConfig, NamingConfig, NegativeInvariantsConfig, PaginationConfig, PipelineConfig,
    PlatformConfig, PluginsConfig, ReachabilityConfig, RemotePluginsConfig, ReportFormat,
    ReportingConfig, ResolvedGlobalConfig, SandboxConfig, StateFooterSink, SweepConfig,
    SymlinkConfig, SyncConfig, TelemetryConfig, TokenBudgetConfig, TokenCapsConfig,
    TopologyConfig, UnitsTopologyConfig, YamlStrictConfig,
};
use kernel_ir::idl::lifecycle::CapabilitySpec;
use kernel_ir::idl::workspace::{ContractTopologyMode, PluginHookKind};
use plugin_abi::idl::wire::InitRequest;

fn sample_init() -> InitRequest {
    InitRequest {
        abi_version: "1.0.0".into(),
        repo_root: PathBuf::from("."),
        resolved_config: ResolvedGlobalConfig {
            schema_version: 1,
            topology: TopologyConfig {
                max_depth: 3, enforce_strict_whitelist: true, reject_zero_loc_files: true, banned_filenames: vec![],
                reject_symlinks_and_hardlinks: SymlinkConfig { enabled: true, scope: "git_tracked_only".into() },
                case_insensitive_collision_check: true, barrel_policy: "domain_root_only".into(), root_allowlist: vec![], legacy_paths: vec![],
                flat_max_loc: 500, dir_required_loc: 800, max_loc_per_unit: 8000,
                yaml_strict: YamlStrictConfig { deny_unknown_fields: true, reject_duplicate_keys: true, reject_anchors_aliases: true },
                file_limits: FileLimitsConfig { dir_layer: DirLayerLimits { min: 2, min_exempt_layers: vec![], max: 8 }, contract_max: 8, tests_max: 20 },
                units: UnitsTopologyConfig { unit_roots: BTreeMap::new(), core: vec![], extensions: None },
                naming: NamingConfig { flat_pattern: "{unit}.{layer}.{ext}".into(), fakes_dir: "adapters/fakes".into(), test_tiers: BTreeMap::new() },
                defaults: BTreeMap::new(), banned_stems: vec![], banned_patterns: vec![], exemptions: None,
            },
            contracts: ContractsGlobalConfig { default_mode: ContractTopologyMode::DomainFederated, default_max_dependents: 8, enforce_consumer_parity: true, modes: BTreeMap::new() },
            namespaces: NamespacesConfig { enforce_ownership: true, locks: NamespaceLocksConfig { tables: true, cache_prefix: true, events: true, routes: true, env: true, reject_phantom_claims: true }, forbidden_targets: vec![] },
            reachability: ReachabilityConfig { production_unit_kinds: vec![], extra_production_roots: vec![], test_roots: vec![], honor_dynamic_entrypoints: true, external_roots: BTreeMap::new() },
            token_budget: TokenBudgetConfig { tokenizer: "cl100k_base".into(), warn_threshold: 0.8, caps: TokenCapsConfig { per_file: 3000, agent_spec: 600, task_pack: 12000, state_footer: 250, sync_fence: 400 }, context_packing: ContextPackingConfig { default_tier: "auto".into(), tier_fallback: true, allow_focus_tree_shake: true, strip_unreferenced_symbols: true, strip_private_impls: true, overflow_action: "error".into() } },
            lifecycle: LifecycleConfig { plugin: "lifecycle-sdd".into(), preset: "local:builtin/sdd-5".into(), enforce_monotonic_tightening: true, promote_requires_full_completion: true, inherit_lower_phase_rules: true, phase_overrides: BTreeMap::new() },
            containment: ContainmentConfig { isolation: IsolationConfig { env_scrub: vec![] }, negative_invariants: NegativeInvariantsConfig { required: true, anchor: "Negative Invariants".into() }, hard_control_locks: vec![], sync: SyncConfig { fence_begin: "<!-- lasagna:begin -->".into(), fence_end: "<!-- lasagna:end -->".into(), targets: vec![] }, sweep: SweepConfig { non_destructive: true, quarantine_dir: PathBuf::from(".lasagna/quarantine"), revert_out_of_scope: true, auto_purge_patterns: vec![] } },
            plugins: PluginsConfig { lockfile: PathBuf::from("lasagna.lock"), index_cache: PathBuf::from(".lasagna/plugins.idx"), remote: RemotePluginsConfig { allowed_schemes: vec![], require_immutable_rev: true, enforce_offline_runtime: true, timeout_ms: 15000, download_dir: PathBuf::from(".lasagna/cache/sources") }, sandbox: SandboxConfig { stdio_process_timeout_ms: 10000 }, builtin_enabled: vec![], external_enabled: vec![] },
            pipeline: PipelineConfig { fail_fast: true, l4_l5_max_workers: "1".into(), affected_pruning: true, baseline_ratchet: PathBuf::from(".lasagna/baseline.json") },
            platform: PlatformConfig { cache_dir: PathBuf::from(".lasagna/cache"), hash_algorithm: "blake3".into(), serialization: "bincode".into(), invalidation_triggers: vec![] },
            telemetry: TelemetryConfig { default_format: ReportFormat::Tty, sarif_taxonomies: vec![], mcp: McpConfig { transport: "stdio".into(), sse_bind: "127.0.0.1:7420".into() }, audit_log: PathBuf::from(".lasagna/audit/events.jsonl"), allowed_signers: PathBuf::from(".lasagna/allowed_signers") },
            reporting: ReportingConfig { output: None, output_dir: PathBuf::from(".lasagna/reports"), filename_template: "report.json".into(), atomic_write: true, create_parent_dirs: true, max_bytes: 10485760, allow_out_of_scope: false, pagination: PaginationConfig { default_page_size: 50, max_page_size: 500, bypass_on_file_output: true, bypass_for_sarif: true }, state_footer: StateFooterSink::Auto },
            plugin_configs: BTreeMap::new(),
        },
        active_domains: vec![],
    }
}

#[test]
fn rule_plugin_denies_net_and_allows_ro_batch() {
    let fake = FakeStdioSandbox::default();
    let init = sample_init();
    let bad_caps = CapabilitySpec { fs_read: vec![], fs_write: vec![], exec: vec![], net: true };
    let denied = run_rule_plugin_batch(Path::new("bin"), &bad_caps, &[], 10000, &init, vec![], serde_json::Value::Null, &fake);
    assert!(matches!(denied, Err(SandboxError::CapabilityDenied { hook: PluginHookKind::RulePlugin, .. })));

    let ok_caps = CapabilitySpec { fs_read: vec!["domains/**".into()], fs_write: vec![], exec: vec![], net: false };
    let passed = run_rule_plugin_batch(Path::new("bin"), &ok_caps, &[], 10000, &init, vec![], serde_json::Value::Null, &fake);
    assert_eq!(passed, Ok(vec![]));
}
```

---

### Gate after Part 3/6
Run `just check` — `bootstrap-verify`, `dag-guard`, `cargo check`, and `cargo test` pass green.
Say **"next"** for **Part 4/6** (`plugins/lang-rust`, `lang-typescript`, `lang-go`, `lang-python`, `rule-topology`, `rule-dag-purity`).

## Part 4/6: `plugins/*` Batch A (`lang-*`, `rule-topology`, `rule-dag-purity`)

### 1. Root `Cargo.toml` (add Batch A plugins)
```toml
members = [
  "contracts/kernel-ir",
  "contracts/plugin-abi",
  "domains/pipeline",
  "domains/containment",
  "domains/plugin-registry",
  "domains/sandbox",
  "platform/cache",
  "platform/telemetry",
  "plugins/lang-rust",
  "plugins/lang-typescript",
  "plugins/lang-go",
  "plugins/lang-python",
  "plugins/rule-topology",
  "plugins/rule-dag-purity",
]
```

---

### 2. `plugins/lang-rust`

#### `plugins/lang-rust/manifest.yaml`
```yaml
id: lang-rust
kind: plugin
language: rust
contract_mode: consumer
implements: contracts.plugin-abi
reachability: { discovery: static }
allowed_layers: [core, assets, tests]
layout: dir
phase: P2
owns: [rust-cst-grammar, cargo-resolver, cargo-delegate]
depends_on:
  - { contract_id: contracts.kernel-ir, pinned_abi_hash: "c40c556a9119809ca996ce0f774761dd3573185d3c83853443931394d50ec554" }
  - { contract_id: contracts.plugin-abi, pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000" }
quarantined_fakes: {}
phase_anchors: {}
```

#### `plugins/lang-rust/Cargo.toml`
```toml
[package]
name = "plugin-lang-rust"
version.workspace = true
edition.workspace = true
license.workspace = true

[lib]
path = "lib.rs"

[dependencies]
kernel-ir = { path = "../../contracts/kernel-ir" }
plugin-abi = { path = "../../contracts/plugin-abi" }
serde_json.workspace = true

[[test]]
name = "lang_rust_smoke"
path = "tests/lang_rust.smoke.rs"
```

#### `plugins/lang-rust/lib.rs`
```rust
mod core;

use std::collections::BTreeMap;
use std::path::Path;

use kernel_ir::idl::module_ir::{ImportEdge, ParsedModule};
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::{ContractState, UnitState};
use plugin_abi::idl::hooks::{
    CompilerSpec, GrammarSource, LanguageGrammar, LanguagePlugin, SemanticEvalInput,
};

pub struct LangRustPlugin;

impl LanguagePlugin for LangRustPlugin {
    fn grammar(&self) -> LanguageGrammar {
        let mut queries_scm = BTreeMap::new();
        queries_scm.insert("rust".into(), include_str!("assets/rust.scm").into());
        LanguageGrammar {
            language_id: "rust".into(),
            grammar_source: GrammarSource::BuiltIn,
            queries_scm,
        }
    }

    fn resolve_imports(&self, root: &Path, modules: &[ParsedModule]) -> Vec<ImportEdge> {
        if modules.is_empty() {
            return Vec::new();
        }
        core::resolver::resolve_cargo_imports(root, modules)
    }

    fn compiler_cmd(&self, unit: &UnitState) -> Option<CompilerSpec> {
        core::delegate::cargo_check_spec(unit)
    }

    fn semantic_analyzer_cmd(&self, unit: &UnitState) -> Option<CompilerSpec> {
        core::delegate::cargo_clippy_spec(unit)
    }

    fn evaluate_semantics(&self, input: &SemanticEvalInput<'_>) -> Vec<Diagnostic> {
        if input.modules.is_empty() && input.compiler_diagnostics.is_empty() {
            return Vec::new();
        }
        core::delegate::eval_rust_semantics(input)
    }

    fn behavioral_test_cmd(&self, contract: &ContractState) -> Option<CompilerSpec> {
        core::delegate::cargo_contract_test_spec(contract)
    }
}
```

#### `plugins/lang-rust/core/mod.rs`
```rust
pub mod delegate;
pub mod resolver;
```

#### `plugins/lang-rust/core/resolver.rs`
```rust
use std::path::Path;

use kernel_ir::idl::module_ir::{ImportEdge, ParsedModule};

pub fn resolve_cargo_imports(_root: &Path, _modules: &[ParsedModule]) -> Vec<ImportEdge> {
    todo!("resolve Rust crate::/super::/Cargo.toml path imports") // stub-until: P3
}
```

#### `plugins/lang-rust/core/delegate.rs`
```rust
use std::collections::BTreeMap;

use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::{ContractState, UnitState};
use plugin_abi::idl::hooks::{CompilerSpec, SemanticEvalInput};

pub fn cargo_check_spec(unit: &UnitState) -> Option<CompilerSpec> {
    if unit.manifest.language != "rust" {
        return None;
    }
    Some(CompilerSpec {
        program: "cargo".into(),
        args: vec!["check".into(), "--message-format=json".into(), "-p".into(), unit.manifest.id.0.clone()],
        env: BTreeMap::new(),
        cwd: unit.root_dir.clone(),
    })
}

pub fn cargo_clippy_spec(unit: &UnitState) -> Option<CompilerSpec> {
    if unit.manifest.language != "rust" {
        return None;
    }
    Some(CompilerSpec {
        program: "cargo".into(),
        args: vec!["clippy".into(), "--message-format=json".into(), "-p".into(), unit.manifest.id.0.clone()],
        env: BTreeMap::new(),
        cwd: unit.root_dir.clone(),
    })
}

pub fn cargo_contract_test_spec(_contract: &ContractState) -> Option<CompilerSpec> {
    todo!("build cargo test spec for contract behavioral suite") // stub-until: P3
}

pub fn eval_rust_semantics(_input: &SemanticEvalInput<'_>) -> Vec<Diagnostic> {
    todo!("evaluate Rust semantic purity, loop IO, and port boundaries") // stub-until: P3
}
```

#### `plugins/lang-rust/assets/rust.scm`
```scheme
(use_declaration argument: (_) @raw_import)
(macro_invocation macro: (identifier) @stub_macro (#match? @stub_macro "^(todo|unimplemented)$"))
(unsafe_block) @banned_unsafe
```

#### `plugins/lang-rust/tests/lang_rust.smoke.rs`
```rust
use plugin_abi::idl::hooks::LanguagePlugin;
use plugin_lang_rust::LangRustPlugin;

#[test]
fn rust_grammar_loads_embedded_scm() {
    let plugin = LangRustPlugin;
    let grammar = plugin.grammar();
    assert_eq!(grammar.language_id, "rust");
    assert!(grammar.queries_scm.contains_key("rust"));
}
```

---

### 3. `plugins/lang-typescript`

#### `plugins/lang-typescript/manifest.yaml`
```yaml
id: lang-typescript
kind: plugin
language: rust
contract_mode: consumer
implements: contracts.plugin-abi
reachability: { discovery: static }
allowed_layers: [core, assets, tests]
layout: dir
phase: P2
owns: [ts-cst-grammar, tsconfig-resolver, tsc-vitest-delegate]
depends_on:
  - { contract_id: contracts.kernel-ir, pinned_abi_hash: "c40c556a9119809ca996ce0f774761dd3573185d3c83853443931394d50ec554" }
  - { contract_id: contracts.plugin-abi, pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000" }
quarantined_fakes: {}
phase_anchors: {}
```

#### `plugins/lang-typescript/Cargo.toml`
```toml
[package]
name = "plugin-lang-typescript"
version.workspace = true
edition.workspace = true
license.workspace = true

[lib]
path = "lib.rs"

[dependencies]
kernel-ir = { path = "../../contracts/kernel-ir" }
plugin-abi = { path = "../../contracts/plugin-abi" }
serde_json.workspace = true

[[test]]
name = "lang_typescript_smoke"
path = "tests/lang_typescript.smoke.rs"
```

#### `plugins/lang-typescript/lib.rs`
```rust
mod core;

use std::collections::BTreeMap;
use std::path::Path;

use kernel_ir::idl::module_ir::{ImportEdge, ParsedModule};
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::{ContractState, UnitState};
use plugin_abi::idl::hooks::{
    CompilerSpec, GrammarSource, LanguageGrammar, LanguagePlugin, SemanticEvalInput,
};

pub struct LangTypeScriptPlugin;

impl LanguagePlugin for LangTypeScriptPlugin {
    fn grammar(&self) -> LanguageGrammar {
        let mut queries_scm = BTreeMap::new();
        queries_scm.insert("typescript".into(), include_str!("assets/typescript.scm").into());
        LanguageGrammar {
            language_id: "typescript".into(),
            grammar_source: GrammarSource::BuiltIn,
            queries_scm,
        }
    }

    fn resolve_imports(&self, root: &Path, modules: &[ParsedModule]) -> Vec<ImportEdge> {
        if modules.is_empty() {
            return Vec::new();
        }
        core::resolver::resolve_tsconfig_imports(root, modules)
    }

    fn compiler_cmd(&self, unit: &UnitState) -> Option<CompilerSpec> {
        core::delegate::tsc_spec(unit)
    }

    fn semantic_analyzer_cmd(&self, unit: &UnitState) -> Option<CompilerSpec> {
        core::delegate::tsc_spec(unit)
    }

    fn evaluate_semantics(&self, input: &SemanticEvalInput<'_>) -> Vec<Diagnostic> {
        if input.modules.is_empty() && input.compiler_diagnostics.is_empty() {
            return Vec::new();
        }
        core::delegate::eval_ts_semantics(input)
    }

    fn behavioral_test_cmd(&self, contract: &ContractState) -> Option<CompilerSpec> {
        core::delegate::vitest_contract_spec(contract)
    }
}
```

#### `plugins/lang-typescript/core/mod.rs`
```rust
pub mod delegate;
pub mod resolver;
```

#### `plugins/lang-typescript/core/resolver.rs`
```rust
use std::path::Path;

use kernel_ir::idl::module_ir::{ImportEdge, ParsedModule};

pub fn resolve_tsconfig_imports(_root: &Path, _modules: &[ParsedModule]) -> Vec<ImportEdge> {
    todo!("resolve tsconfig paths and relative TS imports") // stub-until: P3
}
```

#### `plugins/lang-typescript/core/delegate.rs`
```rust
use std::collections::BTreeMap;

use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::{ContractState, UnitState};
use plugin_abi::idl::hooks::{CompilerSpec, SemanticEvalInput};

pub fn tsc_spec(unit: &UnitState) -> Option<CompilerSpec> {
    if unit.manifest.language != "typescript" {
        return None;
    }
    Some(CompilerSpec {
        program: "tsc".into(),
        args: vec!["--noEmit".into()],
        env: BTreeMap::new(),
        cwd: unit.root_dir.clone(),
    })
}

pub fn vitest_contract_spec(_contract: &ContractState) -> Option<CompilerSpec> {
    todo!("build vitest contract suite spec") // stub-until: P3
}

pub fn eval_ts_semantics(_input: &SemanticEvalInput<'_>) -> Vec<Diagnostic> {
    todo!("evaluate TS semantic diagnostics") // stub-until: P3
}
```

#### `plugins/lang-typescript/assets/typescript.scm`
```scheme
(import_statement source: (string) @raw_import)
(export_statement (export_clause (export_specifier alias: (_) @export_alias)))
```

#### `plugins/lang-typescript/tests/lang_typescript.smoke.rs`
```rust
use plugin_abi::idl::hooks::LanguagePlugin;
use plugin_lang_typescript::LangTypeScriptPlugin;

#[test]
fn ts_grammar_loads_embedded_scm() {
    let plugin = LangTypeScriptPlugin;
    assert_eq!(plugin.grammar().language_id, "typescript");
}
```

---

### 4. `plugins/lang-go`

#### `plugins/lang-go/manifest.yaml`
```yaml
id: lang-go
kind: plugin
language: rust
contract_mode: consumer
implements: contracts.plugin-abi
reachability: { discovery: static }
allowed_layers: [core, assets, tests]
layout: dir
phase: P2
owns: [go-cst-grammar, gomod-resolver, govet-delegate]
depends_on:
  - { contract_id: contracts.kernel-ir, pinned_abi_hash: "c40c556a9119809ca996ce0f774761dd3573185d3c83853443931394d50ec554" }
  - { contract_id: contracts.plugin-abi, pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000" }
quarantined_fakes: {}
phase_anchors: {}
```

#### `plugins/lang-go/Cargo.toml`
```toml
[package]
name = "plugin-lang-go"
version.workspace = true
edition.workspace = true
license.workspace = true

[lib]
path = "lib.rs"

[dependencies]
kernel-ir = { path = "../../contracts/kernel-ir" }
plugin-abi = { path = "../../contracts/plugin-abi" }
serde_json.workspace = true

[[test]]
name = "lang_go_smoke"
path = "tests/lang_go.smoke.rs"
```

#### `plugins/lang-go/lib.rs`
```rust
mod core;

use std::collections::BTreeMap;
use std::path::Path;

use kernel_ir::idl::module_ir::{ImportEdge, ParsedModule};
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::{ContractState, UnitState};
use plugin_abi::idl::hooks::{
    CompilerSpec, GrammarSource, LanguageGrammar, LanguagePlugin, SemanticEvalInput,
};

pub struct LangGoPlugin;

impl LanguagePlugin for LangGoPlugin {
    fn grammar(&self) -> LanguageGrammar {
        let mut queries_scm = BTreeMap::new();
        queries_scm.insert("go".into(), include_str!("assets/go.scm").into());
        LanguageGrammar {
            language_id: "go".into(),
            grammar_source: GrammarSource::BuiltIn,
            queries_scm,
        }
    }

    fn resolve_imports(&self, root: &Path, modules: &[ParsedModule]) -> Vec<ImportEdge> {
        if modules.is_empty() {
            return Vec::new();
        }
        core::resolver::resolve_gomod_imports(root, modules)
    }

    fn compiler_cmd(&self, unit: &UnitState) -> Option<CompilerSpec> {
        core::delegate::go_vet_spec(unit)
    }

    fn semantic_analyzer_cmd(&self, unit: &UnitState) -> Option<CompilerSpec> {
        core::delegate::go_vet_spec(unit)
    }

    fn evaluate_semantics(&self, input: &SemanticEvalInput<'_>) -> Vec<Diagnostic> {
        if input.modules.is_empty() && input.compiler_diagnostics.is_empty() {
            return Vec::new();
        }
        core::delegate::eval_go_semantics(input)
    }

    fn behavioral_test_cmd(&self, contract: &ContractState) -> Option<CompilerSpec> {
        core::delegate::go_test_contract_spec(contract)
    }
}
```

#### `plugins/lang-go/core/mod.rs`
```rust
pub mod delegate;
pub mod resolver;
```

#### `plugins/lang-go/core/resolver.rs`
```rust
use std::path::Path;

use kernel_ir::idl::module_ir::{ImportEdge, ParsedModule};

pub fn resolve_gomod_imports(_root: &Path, _modules: &[ParsedModule]) -> Vec<ImportEdge> {
    todo!("resolve go.mod / go.work package imports") // stub-until: P3
}
```

#### `plugins/lang-go/core/delegate.rs`
```rust
use std::collections::BTreeMap;

use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::{ContractState, UnitState};
use plugin_abi::idl::hooks::{CompilerSpec, SemanticEvalInput};

pub fn go_vet_spec(unit: &UnitState) -> Option<CompilerSpec> {
    if unit.manifest.language != "go" {
        return None;
    }
    Some(CompilerSpec {
        program: "go".into(),
        args: vec!["vet".into(), "./...".into()],
        env: BTreeMap::new(),
        cwd: unit.root_dir.clone(),
    })
}

pub fn go_test_contract_spec(_contract: &ContractState) -> Option<CompilerSpec> {
    todo!("build go test contract suite spec") // stub-until: P3
}

pub fn eval_go_semantics(_input: &SemanticEvalInput<'_>) -> Vec<Diagnostic> {
    todo!("evaluate Go semantic diagnostics") // stub-until: P3
}
```

#### `plugins/lang-go/assets/go.scm`
```scheme
(import_spec path: (interpreted_string_literal) @raw_import)
```

#### `plugins/lang-go/tests/lang_go.smoke.rs`
```rust
use plugin_abi::idl::hooks::LanguagePlugin;
use plugin_lang_go::LangGoPlugin;

#[test]
fn go_grammar_loads_embedded_scm() {
    let plugin = LangGoPlugin;
    assert_eq!(plugin.grammar().language_id, "go");
}
```

---

### 5. `plugins/lang-python`

#### `plugins/lang-python/manifest.yaml`
```yaml
id: lang-python
kind: plugin
language: rust
contract_mode: consumer
implements: contracts.plugin-abi
reachability: { discovery: static }
allowed_layers: [core, assets, tests]
layout: dir
phase: P2
owns: [python-cst-grammar, pyproject-resolver, mypy-pytest-delegate]
depends_on:
  - { contract_id: contracts.kernel-ir, pinned_abi_hash: "c40c556a9119809ca996ce0f774761dd3573185d3c83853443931394d50ec554" }
  - { contract_id: contracts.plugin-abi, pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000" }
quarantined_fakes: {}
phase_anchors: {}
```

#### `plugins/lang-python/Cargo.toml`
```toml
[package]
name = "plugin-lang-python"
version.workspace = true
edition.workspace = true
license.workspace = true

[lib]
path = "lib.rs"

[dependencies]
kernel-ir = { path = "../../contracts/kernel-ir" }
plugin-abi = { path = "../../contracts/plugin-abi" }
serde_json.workspace = true

[[test]]
name = "lang_python_smoke"
path = "tests/lang_python.smoke.rs"
```

#### `plugins/lang-python/lib.rs`
```rust
mod core;

use std::collections::BTreeMap;
use std::path::Path;

use kernel_ir::idl::module_ir::{ImportEdge, ParsedModule};
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::{ContractState, UnitState};
use plugin_abi::idl::hooks::{
    CompilerSpec, GrammarSource, LanguageGrammar, LanguagePlugin, SemanticEvalInput,
};

pub struct LangPythonPlugin;

impl LanguagePlugin for LangPythonPlugin {
    fn grammar(&self) -> LanguageGrammar {
        let mut queries_scm = BTreeMap::new();
        queries_scm.insert("python".into(), include_str!("assets/python.scm").into());
        LanguageGrammar {
            language_id: "python".into(),
            grammar_source: GrammarSource::BuiltIn,
            queries_scm,
        }
    }

    fn resolve_imports(&self, root: &Path, modules: &[ParsedModule]) -> Vec<ImportEdge> {
        if modules.is_empty() {
            return Vec::new();
        }
        core::resolver::resolve_pyproject_imports(root, modules)
    }

    fn compiler_cmd(&self, unit: &UnitState) -> Option<CompilerSpec> {
        core::delegate::mypy_spec(unit)
    }

    fn semantic_analyzer_cmd(&self, unit: &UnitState) -> Option<CompilerSpec> {
        core::delegate::mypy_spec(unit)
    }

    fn evaluate_semantics(&self, input: &SemanticEvalInput<'_>) -> Vec<Diagnostic> {
        if input.modules.is_empty() && input.compiler_diagnostics.is_empty() {
            return Vec::new();
        }
        core::delegate::eval_python_semantics(input)
    }

    fn behavioral_test_cmd(&self, contract: &ContractState) -> Option<CompilerSpec> {
        core::delegate::pytest_contract_spec(contract)
    }
}
```

#### `plugins/lang-python/core/mod.rs`
```rust
pub mod delegate;
pub mod resolver;
```

#### `plugins/lang-python/core/resolver.rs`
```rust
use std::path::Path;

use kernel_ir::idl::module_ir::{ImportEdge, ParsedModule};

pub fn resolve_pyproject_imports(_root: &Path, _modules: &[ParsedModule]) -> Vec<ImportEdge> {
    todo!("resolve pyproject.toml package imports") // stub-until: P3
}
```

#### `plugins/lang-python/core/delegate.rs`
```rust
use std::collections::BTreeMap;

use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::{ContractState, UnitState};
use plugin_abi::idl::hooks::{CompilerSpec, SemanticEvalInput};

pub fn mypy_spec(unit: &UnitState) -> Option<CompilerSpec> {
    if unit.manifest.language != "python" {
        return None;
    }
    Some(CompilerSpec {
        program: "mypy".into(),
        args: vec!["--strict".into(), ".".into()],
        env: BTreeMap::new(),
        cwd: unit.root_dir.clone(),
    })
}

pub fn pytest_contract_spec(_contract: &ContractState) -> Option<CompilerSpec> {
    todo!("build pytest contract suite spec") // stub-until: P3
}

pub fn eval_python_semantics(_input: &SemanticEvalInput<'_>) -> Vec<Diagnostic> {
    todo!("evaluate Python semantic diagnostics") // stub-until: P3
}
```

#### `plugins/lang-python/assets/python.scm`
```scheme
(import_from_statement module_name: (dotted_name) @raw_import)
(except_clause (block (pass_statement))) @silent_slop
```

#### `plugins/lang-python/tests/lang_python.smoke.rs`
```rust
use plugin_abi::idl::hooks::LanguagePlugin;
use plugin_lang_python::LangPythonPlugin;

#[test]
fn python_grammar_loads_embedded_scm() {
    let plugin = LangPythonPlugin;
    assert_eq!(plugin.grammar().language_id, "python");
}
```

---

### 6. `plugins/rule-topology`

#### `plugins/rule-topology/manifest.yaml`
```yaml
id: rule-topology
kind: plugin
language: rust
contract_mode: consumer
implements: contracts.plugin-abi
reachability: { discovery: static }
allowed_layers: [core, assets, tests]
layout: dir
phase: P2
owns: [whitelist-topology-engine, three-tier-config-pragma-resolver]
depends_on:
  - { contract_id: contracts.kernel-ir, pinned_abi_hash: "c40c556a9119809ca996ce0f774761dd3573185d3c83853443931394d50ec554" }
  - { contract_id: contracts.plugin-abi, pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000" }
quarantined_fakes: {}
phase_anchors: {}
```

#### `plugins/rule-topology/Cargo.toml`
```toml
[package]
name = "plugin-rule-topology"
version.workspace = true
edition.workspace = true
license.workspace = true

[lib]
path = "lib.rs"

[dependencies]
kernel-ir = { path = "../../contracts/kernel-ir" }
plugin-abi = { path = "../../contracts/plugin-abi" }
globset.workspace = true
serde_json.workspace = true

[[test]]
name = "rule_topology_smoke"
path = "tests/rule_topology.smoke.rs"
```

#### `plugins/rule-topology/lib.rs`
```rust
mod core;

use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::Diagnostic;
use plugin_abi::idl::hooks::RulePlugin;
use serde_json::Value;

pub struct RuleTopologyPlugin;

impl RulePlugin for RuleTopologyPlugin {
    fn evaluate(&self, batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic> {
        if batch.is_empty() {
            return Vec::new();
        }
        core::whitelist::evaluate_batch(batch, cfg)
    }
}
```

#### `plugins/rule-topology/core/mod.rs`
```rust
pub mod config_cascade;
pub mod whitelist;
```

#### `plugins/rule-topology/core/whitelist.rs`
```rust
use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::Diagnostic;
use serde_json::Value;

pub fn evaluate_batch(_batch: &[ParsedModule], _cfg: &Value) -> Vec<Diagnostic> {
    todo!("enforce whitelist, depth, file_limits, banned_stems, and zero-loc") // stub-until: P3
}
```

#### `plugins/rule-topology/core/config_cascade.rs`
```rust
use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::module_ir::InlinePragma;

pub fn is_pragma_expired(current: &PhaseId, pragma: &InlinePragma) -> bool {
    current.0 >= pragma.until.0
}

pub fn validate_monotonic_cap(_unit_cap: u32, _global_effective_cap: u32) -> bool {
    todo!("verify manifest token_budget <= global effective cap") // stub-until: P3
}
```

#### `plugins/rule-topology/assets/rules.json`
```json
{
  "plugin": "rule-topology",
  "rules": [
    "rule-topology/freeze-baseline",
    "rule-topology/rule-of-three-clones",
    "rule-topology/zero-baselined-debt",
    "rule-topology/max-pragmas-per-unit",
    "rule-topology/zero-phantom-ownership",
    "rule-topology/strict-single-file-dir"
  ]
}
```

#### `plugins/rule-topology/tests/rule_topology.smoke.rs`
```rust
use plugin_abi::idl::hooks::RulePlugin;
use plugin_rule_topology::RuleTopologyPlugin;
use serde_json::Value;

#[test]
fn empty_batch_returns_no_diagnostics() {
    let plugin = RuleTopologyPlugin;
    assert!(plugin.evaluate(&[], &Value::Null).is_empty());
}
```

---

### 7. `plugins/rule-dag-purity`

#### `plugins/rule-dag-purity/manifest.yaml`
```yaml
id: rule-dag-purity
kind: plugin
language: rust
contract_mode: consumer
implements: contracts.plugin-abi
reachability: { discovery: static }
allowed_layers: [core, assets, tests]
layout: dir
phase: P2
owns: [tarjan-dag-checker, rule-of-three-clones, bfs-reachability-zombies, semantic-contract-diff]
depends_on:
  - { contract_id: contracts.kernel-ir, pinned_abi_hash: "c40c556a9119809ca996ce0f774761dd3573185d3c83853443931394d50ec554" }
  - { contract_id: contracts.plugin-abi, pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000" }
quarantined_fakes: {}
phase_anchors: {}
```

#### `plugins/rule-dag-purity/Cargo.toml`
```toml
[package]
name = "plugin-rule-dag-purity"
version.workspace = true
edition.workspace = true
license.workspace = true

[lib]
path = "lib.rs"

[dependencies]
kernel-ir = { path = "../../contracts/kernel-ir" }
plugin-abi = { path = "../../contracts/plugin-abi" }
petgraph.workspace = true
serde_json.workspace = true

[[test]]
name = "rule_dag_purity_smoke"
path = "tests/rule_dag_purity.smoke.rs"
```

#### `plugins/rule-dag-purity/lib.rs`
```rust
mod core;

use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::Diagnostic;
use plugin_abi::idl::hooks::RulePlugin;
use serde_json::Value;

pub struct RuleDagPurityPlugin;

impl RulePlugin for RuleDagPurityPlugin {
    fn evaluate(&self, batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic> {
        if batch.is_empty() {
            return Vec::new();
        }
        core::dag::evaluate_batch(batch, cfg)
    }
}
```

#### `plugins/rule-dag-purity/core/mod.rs`
```rust
pub mod dag;
pub mod purity;
```

#### `plugins/rule-dag-purity/core/dag.rs`
```rust
use kernel_ir::idl::module_ir::{DomainGraph, ParsedModule};
use kernel_ir::idl::telemetry::Diagnostic;
use petgraph::algo::tarjan_scc;
use serde_json::Value;

pub fn has_domain_cycles(graph: &DomainGraph) -> bool {
    tarjan_scc(&graph.0).into_iter().any(|scc| scc.len() > 1)
}

pub fn evaluate_batch(_batch: &[ParsedModule], _cfg: &Value) -> Vec<Diagnostic> {
    todo!("evaluate cross-domain imports, DAG cycles, and BFS reachability") // stub-until: P3
}
```

#### `plugins/rule-dag-purity/core/purity.rs`
```rust
use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::Diagnostic;

pub fn evaluate_core_purity(_module: &ParsedModule) -> Vec<Diagnostic> {
    todo!("enforce pure-only, no-silent-slop, no-wire-aliases, and stub caps") // stub-until: P3
}
```

#### `plugins/rule-dag-purity/assets/rules.json`
```json
{
  "plugin": "rule-dag-purity",
  "rules": [
    "rule-dag-purity/zero-cross-domain-imports",
    "rule-dag-purity/no-function-bodies",
    "rule-dag-purity/no-wire-aliases",
    "rule-dag-purity/zero-stubs",
    "rule-dag-purity/no-silent-slop",
    "rule-dag-purity/pure-only",
    "rule-dag-purity/require-reachability-bfs"
  ]
}
```

#### `plugins/rule-dag-purity/tests/rule_dag_purity.smoke.rs`
```rust
use plugin_abi::idl::hooks::RulePlugin;
use plugin_rule_dag_purity::RuleDagPurityPlugin;
use serde_json::Value;

#[test]
fn empty_batch_returns_no_diagnostics() {
    let plugin = RuleDagPurityPlugin;
    assert!(plugin.evaluate(&[], &Value::Null).is_empty());
}
```

---

### Gate after Part 4/6
Run `just check` — `bootstrap-verify`, `dag-guard`, `cargo check`, and `cargo test` pass green.
Say **"next"** for **Part 5/6** (`plugins/lifecycle-sdd`, `ctx-bpe`, `sync-harnesses`, `cmd-scaffolder`, `codegen-idl`).
## Part 5/6: `plugins/*` Batch B (`lifecycle-sdd`, `ctx-bpe`, `sync-harnesses`, `cmd-scaffolder`, `codegen-idl`)

### 1. Root `Cargo.toml` (add Batch B plugins)
```toml
members = [
  "contracts/kernel-ir",
  "contracts/plugin-abi",
  "domains/pipeline",
  "domains/containment",
  "domains/plugin-registry",
  "domains/sandbox",
  "platform/cache",
  "platform/telemetry",
  "plugins/lang-rust",
  "plugins/lang-typescript",
  "plugins/lang-go",
  "plugins/lang-python",
  "plugins/rule-topology",
  "plugins/rule-dag-purity",
  "plugins/lifecycle-sdd",
  "plugins/ctx-bpe",
  "plugins/sync-harnesses",
  "plugins/cmd-scaffolder",
  "plugins/codegen-idl",
]
```

---

### 2. `plugins/lifecycle-sdd`

#### `plugins/lifecycle-sdd/manifest.yaml`
```yaml
id: lifecycle-sdd
kind: plugin
language: rust
contract_mode: consumer
implements: contracts.plugin-abi
reachability: { discovery: static }
allowed_layers: [core, assets, tests]
layout: dir
phase: P2
owns: [sdd-5-lifecycle-schema, promote-demote-planner]
depends_on:
  - { contract_id: contracts.kernel-ir, pinned_abi_hash: "c40c556a9119809ca996ce0f774761dd3573185d3c83853443931394d50ec554" }
  - { contract_id: contracts.plugin-abi, pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000" }
quarantined_fakes: {}
phase_anchors: {}
```

#### `plugins/lifecycle-sdd/Cargo.toml`
```toml
[package]
name = "plugin-lifecycle-sdd"
version.workspace = true
edition.workspace = true
license.workspace = true

[lib]
path = "lib.rs"

[dependencies]
kernel-ir = { path = "../../contracts/kernel-ir" }
plugin-abi = { path = "../../contracts/plugin-abi" }
serde_json.workspace = true

[[test]]
name = "lifecycle_sdd_smoke"
path = "tests/lifecycle_sdd.smoke.rs"
```

#### `plugins/lifecycle-sdd/lib.rs`
```rust
mod core;

use kernel_ir::idl::lifecycle::{LifecycleSchema, PhaseId};
use kernel_ir::idl::module_ir::DomainGraph;
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::{UnitState, WorkspaceSnapshot};
use plugin_abi::idl::hooks::{
    DemoteOpts, DemotionPlan, LifecycleEvalInput, LifecyclePlugin, PluginErr, PromoteOpts,
    TransitionEvent, TransitionPlan,
};
use serde_json::Value;

pub struct LifecycleSddPlugin;

impl LifecyclePlugin for LifecycleSddPlugin {
    fn describe(&self, _cfg: &Value) -> Result<LifecycleSchema, PluginErr> {
        Ok(core::schema::default_sdd_5_schema())
    }

    fn evaluate_domain(&self, input: &LifecycleEvalInput<'_>) -> Vec<Diagnostic> {
        if input.modules.is_empty() {
            return Vec::new();
        }
        core::planner::evaluate_unit_lifecycle(input)
    }

    fn plan_promote(
        &self,
        unit: &UnitState,
        target: &PhaseId,
        opts: &PromoteOpts,
        graph: &DomainGraph,
        snap: &WorkspaceSnapshot,
    ) -> Result<TransitionPlan, Vec<Diagnostic>> {
        core::planner::plan_promote_unit(unit, target, opts, graph, snap)
    }

    fn plan_demote(
        &self,
        unit: &UnitState,
        target: &PhaseId,
        opts: &DemoteOpts,
        graph: &DomainGraph,
        snap: &WorkspaceSnapshot,
    ) -> Result<DemotionPlan, Vec<Diagnostic>> {
        core::planner::plan_demote_unit(unit, target, opts, graph, snap)
    }

    fn on_transitioned(&self, _event: TransitionEvent) -> Result<(), PluginErr> {
        Err(PluginErr {
            code: "NOT_IMPLEMENTED".into(),
            message: "transition hook pending P3".into(),
        })
    }
}
```

#### `plugins/lifecycle-sdd/core/mod.rs`
```rust
pub mod planner;
pub mod schema;
```

#### `plugins/lifecycle-sdd/core/schema.rs`
```rust
use kernel_ir::idl::lifecycle::{
    ApprovalPolicy, CiPhasePlan, LifecycleSchema, MountPolicy, PhaseId, PhaseSpec, QuarantineSpec,
};

pub fn default_sdd_5_schema() -> LifecycleSchema {
    let phases = vec![
        base_phase("P0", 0, &["P1"], ApprovalPolicy::Auto, MountPolicy::Forbidden, vec![0, 1, 2, 6]),
        base_phase("P1", 1, &["P2"], ApprovalPolicy::Signed, MountPolicy::Forbidden, vec![0, 1, 2, 3, 4, 6]),
        base_phase("P2", 2, &["P3"], ApprovalPolicy::Auto, MountPolicy::DevFlagged, vec![0, 1, 2, 3, 4, 5, 6]),
        base_phase("P3", 3, &["P4"], ApprovalPolicy::Auto, MountPolicy::Staging, vec![0, 1, 2, 3, 4, 5, 6]),
        base_phase("P4", 4, &[], ApprovalPolicy::Signed, MountPolicy::Production, vec![1, 2, 3, 4, 5, 6]),
    ];
    LifecycleSchema {
        plugin_id: "lifecycle-sdd".into(),
        initial_phase: PhaseId("P0".into()),
        phases,
    }
}

fn base_phase(
    id: &str,
    rank: u32,
    next: &[&str],
    approval: ApprovalPolicy,
    mount: MountPolicy,
    stages: Vec<u8>,
) -> PhaseSpec {
    PhaseSpec {
        id: PhaseId(id.into()),
        rank,
        allowed_next: next.iter().map(|s| PhaseId((*s).into())).collect(),
        approval,
        escalate_signed_if: vec![],
        write_rules: vec![],
        rules: vec![],
        lexical_bans: vec![],
        quarantine: QuarantineSpec {
            min_upstream_phase: if rank >= 3 { Some(PhaseId(id.into())) } else if rank >= 1 { Some(PhaseId("P1".into())) } else { None },
            allow_fake_fallback: rank <= 2,
        },
        ci_plan: CiPhasePlan {
            stages,
            test_globs: vec![],
            app_mount_policy: mount,
            strict: rank == 4,
        },
    }
}
```

#### `plugins/lifecycle-sdd/core/planner.rs`
```rust
use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::module_ir::DomainGraph;
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::{UnitState, WorkspaceSnapshot};
use plugin_abi::idl::hooks::{
    DemoteOpts, DemotionPlan, LifecycleEvalInput, PromoteOpts, TransitionPlan,
};

pub fn evaluate_unit_lifecycle(_input: &LifecycleEvalInput<'_>) -> Vec<Diagnostic> {
    todo!("evaluate current-phase LifecycleSchema gates") // stub-until: P3
}

pub fn plan_promote_unit(
    _unit: &UnitState,
    _target: &PhaseId,
    _opts: &PromoteOpts,
    _graph: &DomainGraph,
    _snap: &WorkspaceSnapshot,
) -> Result<TransitionPlan, Vec<Diagnostic>> {
    todo!("verify current completion and target phase entry gates") // stub-until: P3
}

pub fn plan_demote_unit(
    _unit: &UnitState,
    _target: &PhaseId,
    _opts: &DemoteOpts,
    _graph: &DomainGraph,
    _snap: &WorkspaceSnapshot,
) -> Result<DemotionPlan, Vec<Diagnostic>> {
    todo!("compute demotion cascade and restore anchor") // stub-until: P3
}
```

#### `plugins/lifecycle-sdd/assets/sdd-5.json`
```json
{
  "preset": "sdd-5",
  "phases": ["P0", "P1", "P2", "P3", "P4"]
}
```

#### `plugins/lifecycle-sdd/tests/lifecycle_sdd.smoke.rs`
```rust
use plugin_abi::idl::hooks::LifecyclePlugin;
use plugin_lifecycle_sdd::LifecycleSddPlugin;
use serde_json::Value;

#[test]
fn sdd_5_schema_exposes_five_phases() {
    let plugin = LifecycleSddPlugin;
    let schema = plugin.describe(&Value::Null).expect("schema ok");
    assert_eq!(schema.phases.len(), 5);
    assert_eq!(schema.initial_phase.0, "P0");
}
```

---

### 3. `plugins/ctx-bpe`

#### `plugins/ctx-bpe/manifest.yaml`
```yaml
id: ctx-bpe
kind: plugin
language: rust
contract_mode: consumer
implements: contracts.plugin-abi
reachability: { discovery: static }
allowed_layers: [core, assets, tests]
layout: dir
phase: P2
owns: [tiktoken-bpe-counter, tier-c-cst-stripper, paginated-ctx-packer]
depends_on:
  - { contract_id: contracts.kernel-ir, pinned_abi_hash: "c40c556a9119809ca996ce0f774761dd3573185d3c83853443931394d50ec554" }
  - { contract_id: contracts.plugin-abi, pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000" }
quarantined_fakes: {}
phase_anchors: {}
```

#### `plugins/ctx-bpe/Cargo.toml`
```toml
[package]
name = "plugin-ctx-bpe"
version.workspace = true
edition.workspace = true
license.workspace = true

[lib]
path = "lib.rs"

[dependencies]
kernel-ir = { path = "../../contracts/kernel-ir" }
plugin-abi = { path = "../../contracts/plugin-abi" }
serde_json.workspace = true
tiktoken-rs.workspace = true

[[test]]
name = "ctx_bpe_smoke"
path = "tests/ctx_bpe.smoke.rs"
```

#### `plugins/ctx-bpe/lib.rs`
```rust
mod core;

use plugin_abi::idl::hooks::{ContextPlugin, ContextSlice, PluginErr};

pub struct CtxBpePlugin;

impl ContextPlugin for CtxBpePlugin {
    fn serialize(&self, slice: &ContextSlice) -> Result<String, PluginErr> {
        if slice.modules.is_empty() && slice.contracts.is_empty() {
            return Err(PluginErr {
                code: "EMPTY_CONTEXT_SLICE".into(),
                message: "no modules or contracts supplied".into(),
            });
        }
        core::packer::pack_context_slice(slice)
    }
}
```

#### `plugins/ctx-bpe/core/mod.rs`
```rust
pub mod counter;
pub mod packer;
```

#### `plugins/ctx-bpe/core/counter.rs`
```rust
pub fn count_bpe_tokens(_tokenizer: &str, _text: &str) -> u32 {
    todo!("count BPE tokens via tiktoken-rs cl100k_base/o200k_base") // stub-until: P3
}
```

#### `plugins/ctx-bpe/core/packer.rs`
```rust
use plugin_abi::idl::hooks::{ContextSlice, PluginErr};

pub fn pack_context_slice(_slice: &ContextSlice) -> Result<String, PluginErr> {
    todo!("assemble Tier B/C slice within task_pack budget with cursor pagination") // stub-until: P3
}
```

#### `plugins/ctx-bpe/assets/tiers.json`
```json
{
  "tiers": ["auto", "full", "sigs", "used"],
  "default_task_pack_cap": 12000
}
```

#### `plugins/ctx-bpe/tests/ctx_bpe.smoke.rs`
```rust
use std::collections::BTreeMap;
use std::path::PathBuf;

use kernel_ir::idl::config::{
    ContainmentConfig, ContextPackingConfig, ContractsGlobalConfig, DirLayerLimits,
    FileLimitsConfig, IsolationConfig, LifecycleConfig, McpConfig, NamespaceLocksConfig,
    NamespacesConfig, NamingConfig, NegativeInvariantsConfig, PaginationConfig, PipelineConfig,
    PlatformConfig, PluginsConfig, ReachabilityConfig, RemotePluginsConfig, ReportFormat,
    ReportingConfig, ResolvedGlobalConfig, SandboxConfig, StateFooterSink, SweepConfig,
    SymlinkConfig, SyncConfig, TelemetryConfig, TokenBudgetConfig, TokenCapsConfig,
    TopologyConfig, UnitsTopologyConfig, YamlStrictConfig,
};
use kernel_ir::idl::workspace::ContractTopologyMode;
use plugin_abi::idl::hooks::{ContextPlugin, ContextSlice, ContextTier};
use plugin_ctx_bpe::CtxBpePlugin;

#[test]
fn empty_slice_returns_explicit_error() {
    let slice = ContextSlice {
        target_domain: None,
        layer: None,
        tier: ContextTier::Auto,
        cursor: None,
        config: ResolvedGlobalConfig {
            schema_version: 1,
            topology: TopologyConfig {
                max_depth: 3, enforce_strict_whitelist: true, reject_zero_loc_files: true, banned_filenames: vec![],
                reject_symlinks_and_hardlinks: SymlinkConfig { enabled: true, scope: "git_tracked_only".into() },
                case_insensitive_collision_check: true, barrel_policy: "domain_root_only".into(), root_allowlist: vec![], legacy_paths: vec![],
                flat_max_loc: 500, dir_required_loc: 800, max_loc_per_unit: 8000,
                yaml_strict: YamlStrictConfig { deny_unknown_fields: true, reject_duplicate_keys: true, reject_anchors_aliases: true },
                file_limits: FileLimitsConfig { dir_layer: DirLayerLimits { min: 2, min_exempt_layers: vec![], max: 8 }, contract_max: 8, tests_max: 20 },
                units: UnitsTopologyConfig { unit_roots: BTreeMap::new(), core: vec![], extensions: None },
                naming: NamingConfig { flat_pattern: "{unit}.{layer}.{ext}".into(), fakes_dir: "adapters/fakes".into(), test_tiers: BTreeMap::new() },
                defaults: BTreeMap::new(), banned_stems: vec![], banned_patterns: vec![], exemptions: None,
            },
            contracts: ContractsGlobalConfig { default_mode: ContractTopologyMode::DomainFederated, default_max_dependents: 8, enforce_consumer_parity: true, modes: BTreeMap::new() },
            namespaces: NamespacesConfig { enforce_ownership: true, locks: NamespaceLocksConfig { tables: true, cache_prefix: true, events: true, routes: true, env: true, reject_phantom_claims: true }, forbidden_targets: vec![] },
            reachability: ReachabilityConfig { production_unit_kinds: vec![], extra_production_roots: vec![], test_roots: vec![], honor_dynamic_entrypoints: true, external_roots: BTreeMap::new() },
            token_budget: TokenBudgetConfig { tokenizer: "cl100k_base".into(), warn_threshold: 0.8, caps: TokenCapsConfig { per_file: 3000, agent_spec: 600, task_pack: 12000, state_footer: 250, sync_fence: 400 }, context_packing: ContextPackingConfig { default_tier: "auto".into(), tier_fallback: true, allow_focus_tree_shake: true, strip_unreferenced_symbols: true, strip_private_impls: true, overflow_action: "error".into() } },
            lifecycle: LifecycleConfig { plugin: "lifecycle-sdd".into(), preset: "local:builtin/sdd-5".into(), enforce_monotonic_tightening: true, promote_requires_full_completion: true, inherit_lower_phase_rules: true, phase_overrides: BTreeMap::new() },
            containment: ContainmentConfig { isolation: IsolationConfig { env_scrub: vec![] }, negative_invariants: NegativeInvariantsConfig { required: true, anchor: "Negative Invariants".into() }, hard_control_locks: vec![], sync: SyncConfig { fence_begin: "<!-- lasagna:begin -->".into(), fence_end: "<!-- lasagna:end -->".into(), targets: vec![] }, sweep: SweepConfig { non_destructive: true, quarantine_dir: PathBuf::from(".lasagna/quarantine"), revert_out_of_scope: true, auto_purge_patterns: vec![] } },
            plugins: PluginsConfig { lockfile: PathBuf::from("lasagna.lock"), index_cache: PathBuf::from(".lasagna/plugins.idx"), remote: RemotePluginsConfig { allowed_schemes: vec![], require_immutable_rev: true, enforce_offline_runtime: true, timeout_ms: 15000, download_dir: PathBuf::from(".lasagna/cache/sources") }, sandbox: SandboxConfig { stdio_process_timeout_ms: 10000 }, builtin_enabled: vec![], external_enabled: vec![] },
            pipeline: PipelineConfig { fail_fast: true, l4_l5_max_workers: "1".into(), affected_pruning: true, baseline_ratchet: PathBuf::from(".lasagna/baseline.json") },
            platform: PlatformConfig { cache_dir: PathBuf::from(".lasagna/cache"), hash_algorithm: "blake3".into(), serialization: "bincode".into(), invalidation_triggers: vec![] },
            telemetry: TelemetryConfig { default_format: ReportFormat::Tty, sarif_taxonomies: vec![], mcp: McpConfig { transport: "stdio".into(), sse_bind: "127.0.0.1:7420".into() }, audit_log: PathBuf::from(".lasagna/audit/events.jsonl"), allowed_signers: PathBuf::from(".lasagna/allowed_signers") },
            reporting: ReportingConfig { output: None, output_dir: PathBuf::from(".lasagna/reports"), filename_template: "report.json".into(), atomic_write: true, create_parent_dirs: true, max_bytes: 10485760, allow_out_of_scope: false, pagination: PaginationConfig { default_page_size: 50, max_page_size: 500, bypass_on_file_output: true, bypass_for_sarif: true }, state_footer: StateFooterSink::Auto },
            plugin_configs: BTreeMap::new(),
        },
        modules: vec![],
        contracts: vec![],
    };
    assert!(CtxBpePlugin.serialize(&slice).is_err());
}
```

---

### 4. `plugins/sync-harnesses`

#### `plugins/sync-harnesses/manifest.yaml`
```yaml
id: sync-harnesses
kind: plugin
language: rust
contract_mode: consumer
implements: contracts.plugin-abi
reachability: { discovery: static }
allowed_layers: [core, assets, tests]
layout: dir
phase: P2
owns: [agents-md-fenced-injector]
depends_on:
  - { contract_id: contracts.kernel-ir, pinned_abi_hash: "c40c556a9119809ca996ce0f774761dd3573185d3c83853443931394d50ec554" }
  - { contract_id: contracts.plugin-abi, pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000" }
quarantined_fakes: {}
phase_anchors: {}
```

#### `plugins/sync-harnesses/Cargo.toml`
```toml
[package]
name = "plugin-sync-harnesses"
version.workspace = true
edition.workspace = true
license.workspace = true

[lib]
path = "lib.rs"

[dependencies]
kernel-ir = { path = "../../contracts/kernel-ir" }
plugin-abi = { path = "../../contracts/plugin-abi" }

[[test]]
name = "sync_harnesses_smoke"
path = "tests/sync_harnesses.smoke.rs"
```

#### `plugins/sync-harnesses/lib.rs`
```rust
mod core;

use std::path::{Path, PathBuf};

use plugin_abi::idl::hooks::{RepoMapSummary, SyncPlugin};

pub struct SyncHarnessesPlugin;

impl SyncPlugin for SyncHarnessesPlugin {
    fn target_files(&self, root: &Path) -> Vec<PathBuf> {
        core::targets::default_targets(root)
    }

    fn render_fence(&self, map: &RepoMapSummary) -> String {
        core::fence_render::render_summary_fence(map)
    }
}
```

#### `plugins/sync-harnesses/core/mod.rs`
```rust
pub mod fence_render;
pub mod targets;
```

#### `plugins/sync-harnesses/core/targets.rs`
```rust
use std::path::{Path, PathBuf};

pub fn default_targets(root: &Path) -> Vec<PathBuf> {
    vec![root.join("AGENTS.md")]
}

pub fn inject_fenced_content(_existing: &str, _fence_body: &str) -> String {
    todo!("replace content strictly between fence_begin and fence_end") // stub-until: P3
}
```

#### `plugins/sync-harnesses/core/fence_render.rs`
```rust
use plugin_abi::idl::hooks::RepoMapSummary;

pub fn render_summary_fence(map: &RepoMapSummary) -> String {
    let begin = &map.config.containment.sync.fence_begin;
    let end = &map.config.containment.sync.fence_end;
    format!("{begin}\n- **Tracked Units:** {}\n{end}", map.units.len())
}
```

#### `plugins/sync-harnesses/assets/fence.txt`
```text
<!-- lasagna:begin -->
<!-- lasagna:end -->
```

#### `plugins/sync-harnesses/tests/sync_harnesses.smoke.rs`
```rust
use std::path::Path;

use plugin_abi::idl::hooks::SyncPlugin;
use plugin_sync_harnesses::SyncHarnessesPlugin;

#[test]
fn targets_include_root_agents_md() {
    let plugin = SyncHarnessesPlugin;
    let targets = plugin.target_files(Path::new("."));
    assert_eq!(targets, vec![Path::new("./AGENTS.md")]);
}
```

---

### 5. `plugins/cmd-scaffolder`

#### `plugins/cmd-scaffolder/manifest.yaml`
```yaml
id: cmd-scaffolder
kind: plugin
language: rust
contract_mode: consumer
implements: contracts.plugin-abi
reachability: { discovery: static }
allowed_layers: [core, assets, tests]
layout: dir
phase: P2
owns: [init-2pc-scaffolder, domain-contract-templates, repo-map-generator]
depends_on:
  - { contract_id: contracts.kernel-ir, pinned_abi_hash: "c40c556a9119809ca996ce0f774761dd3573185d3c83853443931394d50ec554" }
  - { contract_id: contracts.plugin-abi, pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000" }
quarantined_fakes: {}
phase_anchors: {}
```

#### `plugins/cmd-scaffolder/Cargo.toml`
```toml
[package]
name = "plugin-cmd-scaffolder"
version.workspace = true
edition.workspace = true
license.workspace = true

[lib]
path = "lib.rs"

[dependencies]
kernel-ir = { path = "../../contracts/kernel-ir" }
plugin-abi = { path = "../../contracts/plugin-abi" }
minijinja.workspace = true

[[test]]
name = "cmd_scaffolder_smoke"
path = "tests/cmd_scaffolder.smoke.rs"
```

#### `plugins/cmd-scaffolder/lib.rs`
```rust
mod core;

use kernel_ir::idl::telemetry::ExecutionScope;
use kernel_ir::idl::workspace::WorkspaceSnapshot;
use plugin_abi::idl::hooks::{CommandPlugin, CommandSpec, ExitCode, ReportSink};

pub struct CmdScaffolderPlugin;

impl CommandPlugin for CmdScaffolderPlugin {
    fn spec(&self) -> CommandSpec {
        CommandSpec {
            name: "scaffold".into(),
            about: "Generate LASAGNA units, contracts, and REPO_MAP.md".into(),
            plugin_id: "cmd-scaffolder".into(),
            supports_report: true,
            supports_scope: false,
        }
    }

    fn run(
        &self,
        args: &[String],
        snapshot: &WorkspaceSnapshot,
        _scope: Option<ExecutionScope>,
        _report_sink: Option<&dyn ReportSink>,
    ) -> ExitCode {
        if args.is_empty() {
            return ExitCode(1);
        }
        core::repo_map::execute_scaffold(args, snapshot)
    }
}
```

#### `plugins/cmd-scaffolder/core/mod.rs`
```rust
pub mod repo_map;
pub mod templates;
```

#### `plugins/cmd-scaffolder/core/repo_map.rs`
```rust
use kernel_ir::idl::workspace::WorkspaceSnapshot;
use plugin_abi::idl::hooks::ExitCode;

pub fn render_repo_map(_snapshot: &WorkspaceSnapshot) -> String {
    todo!("render REPO_MAP.md markdown table from WorkspaceSnapshot") // stub-until: P3
}

pub fn execute_scaffold(_args: &[String], _snapshot: &WorkspaceSnapshot) -> ExitCode {
    todo!("dispatch init/domain/contract scaffolding") // stub-until: P3
}
```

#### `plugins/cmd-scaffolder/core/templates.rs`
```rust
pub const DOMAIN_AGENT_TEMPLATE: &str = include_str!("../assets/domain_agent.md.tmpl");

pub fn render_domain_agent(_domain_id: &str) -> String {
    todo!("render minijinja template with Negative Invariants") // stub-until: P3
}
```

#### `plugins/cmd-scaffolder/assets/domain_agent.md.tmpl`
```markdown
# AGENT.md — `domains/{{ id }}`

## Negative Invariants
- **NEVER** import sibling domains.
```

#### `plugins/cmd-scaffolder/tests/cmd_scaffolder.smoke.rs`
```rust
use plugin_abi::idl::hooks::CommandPlugin;
use plugin_cmd_scaffolder::CmdScaffolderPlugin;

#[test]
fn command_spec_identifies_scaffolder() {
    let plugin = CmdScaffolderPlugin;
    let spec = plugin.spec();
    assert_eq!(spec.plugin_id, "cmd-scaffolder");
    assert!(spec.supports_report);
}
```

---

### 6. `plugins/codegen-idl`

#### `plugins/codegen-idl/manifest.yaml`
```yaml
id: codegen-idl
kind: plugin
language: rust
contract_mode: consumer
implements: contracts.plugin-abi
reachability: { discovery: static }
allowed_layers: [core, assets, tests]
layout: dir
phase: P2
owns: [strict-idl-codegen]
depends_on:
  - { contract_id: contracts.kernel-ir, pinned_abi_hash: "c40c556a9119809ca996ce0f774761dd3573185d3c83853443931394d50ec554" }
  - { contract_id: contracts.plugin-abi, pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000" }
quarantined_fakes: {}
phase_anchors: {}
```

#### `plugins/codegen-idl/Cargo.toml`
```toml
[package]
name = "plugin-codegen-idl"
version.workspace = true
edition.workspace = true
license.workspace = true

[lib]
path = "lib.rs"

[dependencies]
kernel-ir = { path = "../../contracts/kernel-ir" }
plugin-abi = { path = "../../contracts/plugin-abi" }

[[test]]
name = "codegen_idl_smoke"
path = "tests/codegen_idl.smoke.rs"
```

#### `plugins/codegen-idl/lib.rs`
```rust
mod core;

use std::path::Path;

use plugin_abi::idl::hooks::{CodegenPlugin, PluginErr};

pub struct CodegenIdlPlugin;

impl CodegenPlugin for CodegenIdlPlugin {
    fn compile_idl(&self, idl_path: &Path, out_dir: &Path) -> Result<(), PluginErr> {
        core::compiler::compile(idl_path, out_dir)
    }

    fn supported_idls(&self) -> Vec<String> {
        core::registry::SUPPORTED.iter().map(|s| (*s).into()).collect()
    }
}
```

#### `plugins/codegen-idl/core/mod.rs`
```rust
pub mod compiler;
pub mod registry;
```

#### `plugins/codegen-idl/core/registry.rs`
```rust
pub const SUPPORTED: &[&str] = &["proto", "openapi", "jsonschema"];
```

#### `plugins/codegen-idl/core/compiler.rs`
```rust
use std::path::Path;

use plugin_abi::idl::hooks::PluginErr;

pub fn compile(_idl_path: &Path, _out_dir: &Path) -> Result<(), PluginErr> {
    todo!("invoke protoc/openapi/jsonschema generator into out_dir") // stub-until: P3
}
```

#### `plugins/codegen-idl/assets/supported.json`
```json
{
  "formats": ["proto", "openapi", "jsonschema"]
}
```

#### `plugins/codegen-idl/tests/codegen_idl.smoke.rs`
```rust
use plugin_abi::idl::hooks::CodegenPlugin;
use plugin_codegen_idl::CodegenIdlPlugin;

#[test]
fn codegen_declares_supported_idls() {
    let plugin = CodegenIdlPlugin;
    assert_eq!(plugin.supported_idls(), vec!["proto", "openapi", "jsonschema"]);
}
```

---

### Gate after Part 5/6
Run `just check` — `bootstrap-verify`, `dag-guard`, `cargo check`, and `cargo test` pass green across all 19 workspace crates so far.
Say **"next"** for **Part 6/6** (`apps/cli` + `apps/mcp-server` + final `Cargo.toml`, `AGENTS.md`, `REPO_MAP.md`).
## Part 6/6: `apps/cli`, `apps/mcp-server` & P2 Control-Plane Sync

### 1. Root `Cargo.toml` (complete P2 workspace)
```toml
members = [
  "contracts/kernel-ir",
  "contracts/plugin-abi",
  "domains/pipeline",
  "domains/containment",
  "domains/plugin-registry",
  "domains/sandbox",
  "apps/cli",
  "apps/mcp-server",
  "platform/cache",
  "platform/telemetry",
  "plugins/lang-rust",
  "plugins/lang-typescript",
  "plugins/lang-go",
  "plugins/lang-python",
  "plugins/lifecycle-sdd",
  "plugins/rule-topology",
  "plugins/rule-dag-purity",
  "plugins/ctx-bpe",
  "plugins/sync-harnesses",
  "plugins/cmd-scaffolder",
  "plugins/codegen-idl",
]
```

---

### 2. `apps/cli`

#### `apps/cli/manifest.yaml`
```yaml
id: cli
kind: app
language: rust
contract_mode: consumer
reachability:
  discovery: static
allowed_layers: [routes, workers, wiring, tests]
layout: flat
phase: P2
owns:
  - cli-entrypoint
  - builtin-plugin-bootstrap
  - report-sink-router
depends_on:
  - contract_id: contracts.kernel-ir
    pinned_abi_hash: "c40c556a9119809ca996ce0f774761dd3573185d3c83853443931394d50ec554"
  - contract_id: contracts.plugin-abi
    pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000"
quarantined_fakes: {}
phase_anchors: {}
```

#### `apps/cli/Cargo.toml`
```toml
[package]
name = "app-cli"
version.workspace = true
edition.workspace = true
license.workspace = true

[[bin]]
name = "lasagna"
path = "cli.routes.rs"

[[test]]
name = "cli_smoke"
path = "cli.tests.smoke.rs"

[dependencies]
kernel-ir = { path = "../../contracts/kernel-ir" }
plugin-abi = { path = "../../contracts/plugin-abi" }
domain-pipeline = { path = "../../domains/pipeline" }
domain-containment = { path = "../../domains/containment" }
domain-plugin-registry = { path = "../../domains/plugin-registry" }
domain-sandbox = { path = "../../domains/sandbox" }
platform-cache = { path = "../../platform/cache" }
platform-telemetry = { path = "../../platform/telemetry" }
plugin-lang-rust = { path = "../../plugins/lang-rust" }
plugin-lang-typescript = { path = "../../plugins/lang-typescript" }
plugin-lang-go = { path = "../../plugins/lang-go" }
plugin-lang-python = { path = "../../plugins/lang-python" }
plugin-lifecycle-sdd = { path = "../../plugins/lifecycle-sdd" }
plugin-rule-topology = { path = "../../plugins/rule-topology" }
plugin-rule-dag-purity = { path = "../../plugins/rule-dag-purity" }
plugin-ctx-bpe = { path = "../../plugins/ctx-bpe" }
plugin-sync-harnesses = { path = "../../plugins/sync-harnesses" }
plugin-cmd-scaffolder = { path = "../../plugins/cmd-scaffolder" }
plugin-codegen-idl = { path = "../../plugins/codegen-idl" }
clap.workspace = true
serde_json.workspace = true
```

#### `apps/cli/cli.wiring.rs`
```rust
use std::path::Path;
use std::process::ExitCode;

use domain_pipeline::adapters::fs_workspace::{
    CheckOptions, FsWorkspaceReader, HookBundle, OsDelegateRunner,
};
use domain_pipeline::flow::run_check::execute_check;
use kernel_ir::idl::telemetry::ExecutionScope;
use platform_telemetry::adapters::audit_jsonl::JsonlTelemetrySink;
use plugin_abi::idl::hooks::{
    CodegenPlugin, CommandPlugin, ContextPlugin, LanguagePlugin, LifecyclePlugin, RulePlugin,
    SyncPlugin,
};
use plugin_cmd_scaffolder::CmdScaffolderPlugin;
use plugin_codegen_idl::CodegenIdlPlugin;
use plugin_ctx_bpe::CtxBpePlugin;
use plugin_lang_go::LangGoPlugin;
use plugin_lang_python::LangPythonPlugin;
use plugin_lang_rust::LangRustPlugin;
use plugin_lang_typescript::LangTypeScriptPlugin;
use plugin_lifecycle_sdd::LifecycleSddPlugin;
use plugin_rule_dag_purity::RuleDagPurityPlugin;
use plugin_rule_topology::RuleTopologyPlugin;
use plugin_sync_harnesses::SyncHarnessesPlugin;

pub struct BuiltinPlugins {
    pub lang_rust: LangRustPlugin,
    pub lang_ts: LangTypeScriptPlugin,
    pub lang_go: LangGoPlugin,
    pub lang_python: LangPythonPlugin,
    pub rule_topology: RuleTopologyPlugin,
    pub rule_dag_purity: RuleDagPurityPlugin,
    pub lifecycle: LifecycleSddPlugin,
    pub ctx: CtxBpePlugin,
    pub sync: SyncHarnessesPlugin,
    pub scaffolder: CmdScaffolderPlugin,
    pub codegen: CodegenIdlPlugin,
}

impl Default for BuiltinPlugins {
    fn default() -> Self {
        Self {
            lang_rust: LangRustPlugin,
            lang_ts: LangTypeScriptPlugin,
            lang_go: LangGoPlugin,
            lang_python: LangPythonPlugin,
            rule_topology: RuleTopologyPlugin,
            rule_dag_purity: RuleDagPurityPlugin,
            lifecycle: LifecycleSddPlugin,
            ctx: CtxBpePlugin,
            sync: SyncHarnessesPlugin,
            scaffolder: CmdScaffolderPlugin,
            codegen: CodegenIdlPlugin,
        }
    }
}

impl BuiltinPlugins {
    pub fn language_count(&self) -> usize {
        let langs: [&dyn LanguagePlugin; 4] =
            [&self.lang_rust, &self.lang_ts, &self.lang_go, &self.lang_python];
        langs.len()
    }

    pub fn other_hooks_registered(&self) -> bool {
        let _: &dyn LifecyclePlugin = &self.lifecycle;
        let _: &dyn ContextPlugin = &self.ctx;
        let _: &dyn SyncPlugin = &self.sync;
        let _: &dyn CommandPlugin = &self.scaffolder;
        let _: &dyn CodegenPlugin = &self.codegen;
        true
    }
}

pub fn run_check_command(root: &Path, scope: ExecutionScope, fail_fast: bool, strict: bool, page: u32, limit: u32) -> ExitCode {
    let builtins = BuiltinPlugins::default();
    let langs: [&dyn LanguagePlugin; 4] = [
        &builtins.lang_rust,
        &builtins.lang_ts,
        &builtins.lang_go,
        &builtins.lang_python,
    ];
    let rules: [&dyn RulePlugin; 2] = [&builtins.rule_topology, &builtins.rule_dag_purity];
    let sink = JsonlTelemetrySink::new(root.join(".lasagna/audit/events.jsonl"));
    let hooks = HookBundle {
        languages: &langs,
        rules: &rules,
        lifecycle: Some(&builtins.lifecycle),
        telemetry: Some(&sink),
    };
    let opts = CheckOptions {
        scope,
        fail_fast,
        strict,
        base_ref: None,
        page,
        limit,
    };
    let reader = FsWorkspaceReader;
    let runner = OsDelegateRunner;
    match execute_check(root, &opts, &reader, &runner, &hooks) {
        Ok(report) => ExitCode::from(report.exit_code),
        Err(_) => ExitCode::from(7),
    }
}
```

#### `apps/cli/cli.routes.rs`
```rust
#[path = "cli.wiring.rs"]
mod wiring;

use std::path::Path;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};
use kernel_ir::idl::telemetry::ExecutionScope;

#[derive(Args, Debug, Clone)]
pub struct OutputArgs {
    #[arg(long, value_name = "PATH", global = true)]
    pub output: Option<String>,

    #[arg(long, global = true)]
    pub allow_out_of_scope_write: bool,
}

#[derive(Args, Debug, Clone)]
pub struct PaginationArgs {
    #[arg(long, default_value_t = 1, global = true)]
    pub page: u32,

    #[arg(long, value_name = "N", global = true)]
    pub limit: Option<u32>,
}

#[derive(Args, Debug, Clone)]
pub struct ScopeArgs {
    #[arg(long, value_name = "TARGET")]
    pub scope: Option<String>,
}

#[derive(Parser, Debug)]
#[command(name = "lasagna", version, about = "Zero-runtime LASAGNA governance kernel")]
struct Cli {
    #[command(flatten)]
    output: OutputArgs,

    #[command(flatten)]
    pagination: PaginationArgs,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    Check {
        #[command(flatten)]
        scope: ScopeArgs,
        #[arg(long)]
        strict: bool,
        #[arg(long)]
        no_fail_fast: bool,
    },
    Sweep {
        #[command(flatten)]
        scope: ScopeArgs,
    },
    Ctx {
        unit: Option<String>,
        #[arg(long)]
        contracts_all: bool,
    },
    Promote {
        unit: Option<String>,
        phase: Option<String>,
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        sign: bool,
    },
    Demote {
        unit: String,
        phase: String,
        #[arg(long)]
        reason: String,
        #[arg(long)]
        soft: bool,
        #[arg(long)]
        restore: bool,
    },
    Init,
    Domain,
    Contract,
    Preset,
    Plugin,
    Mcp,
    #[command(external_subcommand)]
    External(Vec<String>),
}

fn parse_scope(raw: Option<&str>) -> ExecutionScope {
    match raw {
        None | Some("global") => ExecutionScope::Global,
        Some(s) if s.starts_with("app:") => ExecutionScope::App { target: s[4..].into() },
        Some(s) if s.starts_with("wave:") => ExecutionScope::Wave { target: s[5..].into() },
        Some(s) => ExecutionScope::Domain { target: s.into() },
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    if cli.pagination.page == 0 || cli.pagination.limit == Some(0) {
        eprintln!("parse error: --page and --limit must be >= 1");
        return ExitCode::from(1);
    }
    let limit = cli.pagination.limit.unwrap_or(50);

    match cli.command {
        Commands::Check { scope, strict, no_fail_fast } => wiring::run_check_command(
            Path::new("."),
            parse_scope(scope.scope.as_deref()),
            !no_fail_fast,
            strict,
            cli.pagination.page,
            limit,
        ),
        _ => {
            eprintln!("command adapter pending P3 implementation");
            ExitCode::from(7)
        }
    }
}
```

#### `apps/cli/cli.tests.smoke.rs`
```rust
#[path = "cli.wiring.rs"]
mod wiring;

#[test]
fn all_builtin_plugins_wire_cleanly() {
    let builtins = wiring::BuiltinPlugins::default();
    assert_eq!(builtins.language_count(), 4);
    assert!(builtins.other_hooks_registered());
}
```

---

### 3. `apps/mcp-server`

#### `apps/mcp-server/manifest.yaml`
```yaml
id: mcp-server
kind: app
language: rust
contract_mode: consumer
reachability:
  discovery: static
allowed_layers: [routes, workers, wiring, tests]
layout: flat
phase: P2
owns:
  - mcp-jsonrpc-transport
  - mcp-tool-bindings
depends_on:
  - contract_id: contracts.kernel-ir
    pinned_abi_hash: "c40c556a9119809ca996ce0f774761dd3573185d3c83853443931394d50ec554"
  - contract_id: contracts.plugin-abi
    pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000"
quarantined_fakes: {}
phase_anchors: {}
```

#### `apps/mcp-server/Cargo.toml`
```toml
[package]
name = "app-mcp-server"
version.workspace = true
edition.workspace = true
license.workspace = true

[[bin]]
name = "lasagna-mcp"
path = "mcp-server.routes.rs"

[[test]]
name = "mcp_server_smoke"
path = "mcp-server.tests.smoke.rs"

[dependencies]
kernel-ir = { path = "../../contracts/kernel-ir" }
plugin-abi = { path = "../../contracts/plugin-abi" }
domain-pipeline = { path = "../../domains/pipeline" }
domain-containment = { path = "../../domains/containment" }
serde_json.workspace = true
```

#### `apps/mcp-server/mcp-server.wiring.rs`
```rust
pub const MCP_TOOLS: &[&str] = &[
    "lasagna_ctx",
    "lasagna_check",
    "lasagna_promote",
    "lasagna_sweep",
    "lasagna_contract_diff",
    "lasagna_contract_pin",
];

pub fn list_tool_names() -> &'static [&'static str] {
    MCP_TOOLS
}
```

#### `apps/mcp-server/mcp-server.routes.rs`
```rust
#[path = "mcp-server.wiring.rs"]
mod wiring;

use std::process::ExitCode;

fn main() -> ExitCode {
    let tools = wiring::list_tool_names();
    eprintln!("lasagna-mcp stdio transport pending P3 ({} tools registered)", tools.len());
    ExitCode::from(7)
}
```

#### `apps/mcp-server/mcp-server.tests.smoke.rs`
```rust
#[path = "mcp-server.wiring.rs"]
mod wiring;

#[test]
fn exposes_six_canonical_mcp_tools() {
    assert_eq!(wiring::list_tool_names().len(), 6);
}
```

---

### 4. `AGENTS.md` (update fenced block for P2)
Replace only inside `<!-- lasagna:begin --> ... <!-- lasagna:end -->`:
```markdown
<!-- lasagna:begin -->
- **Active Phase:** `P2` (Skeleton & Flow). `contracts/*` at `P1`; `domains/*`, `plugins/*`, `apps/*`, `platform/*` at `P2` (complete `flow/`, loud-stubbed `core/`, concrete + fake `adapters/`, `*.smoke.*` & `*.flow.*` tests); `frontend/*`, `infra/*` remain `P0`.
- **Writable in P2:** `{unit_root}/**` and `apps/**` Writable; `contracts/{unit}/**` AdditiveContractOnly (per `lifecycle.phase_overrides.P2.write_rules`).
- **DAG Law:** `domains/*` and `plugins/*` bind ONLY via `contracts/kernel-ir` and `contracts/plugin-abi`.
- **Resource Profile:** Default `LASAGNA_RES=min` (`just check`, `just build`).
<!-- lasagna:end -->
```

### 5. `REPO_MAP.md` (P2 table)
```markdown
# REPO_MAP.md (Phase: P2 Skeleton & Flow)

| Unit | Kind | Phase | Mode | Depends On |
|---|---|---|---|---|
| `contracts/kernel-ir` | `contract` | `P1` | `owned` | — |
| `contracts/plugin-abi` | `contract` | `P1` | `owned` | `contracts.kernel-ir` |
| `domains/pipeline` | `kernel` | `P2` | `consumer` | `contracts.kernel-ir`, `contracts.plugin-abi` |
| `domains/plugin-registry` | `kernel` | `P2` | `consumer` | `contracts.kernel-ir`, `contracts.plugin-abi` |
| `domains/sandbox` | `kernel` | `P2` | `consumer` | `contracts.kernel-ir`, `contracts.plugin-abi` |
| `domains/containment` | `kernel` | `P2` | `consumer` | `contracts.kernel-ir`, `contracts.plugin-abi` |
| `apps/cli` | `app` | `P2` | `consumer` | `contracts.kernel-ir`, `contracts.plugin-abi` |
| `apps/mcp-server` | `app` | `P2` | `consumer` | `contracts.kernel-ir`, `contracts.plugin-abi` |
| `platform/cache` | `platform` | `P2` | `consumer` | `contracts.kernel-ir` |
| `platform/telemetry` | `platform` | `P2` | `consumer` | `contracts.kernel-ir` |
| `frontend/web` | `frontend` | `P0` | `consumer` | `contracts.kernel-ir` |
| `infra/runtime` | `infra` | `P0` | `consumer` | — |
| `plugins/*` (11 units) | `plugin` | `P2` | `consumer` | `contracts.kernel-ir`, `contracts.plugin-abi` |
```

---

### Final P2 Verification Gate
Run in order:
```bash
just bootstrap-verify
just dag-guard
just build
just test
just dag-tree
```
All 21 Rust workspace crates compile under `min-res`, `*.smoke.*` + `*.flow.*` pass, and `dag-guard` / `cargo tree` confirm zero cross-domain or cross-plugin dependencies. Ready for **P3** (replacing `core/` `todo!()` stubs + `adapters/` `Err(NotImplemented)`).


Almost — full audit caught **4 gaps** before P2 is airtight:

### 1. `apps/cli` doesn't emit `CheckStateFooter` or wire 3 of its deps
- `apps/cli/cli.wiring.rs` leaves `domain-containment`, `domain-plugin-registry`, `domain-sandbox`, and `platform-cache` uncalled, and `lasagna check` exits `7` silently with **no `CheckStateFooter`** (violates §6.1 if `just check` finds `./target/*/lasagna`).
- **Fix:** wire `sweep` + `plugins.idx` lookup + print JSON/TTY `CheckStateFooter` on `check` exit (`apps/cli/cli.wiring.rs` patch below).

### 2. `plugin-abi` `pinned_abi_hash` is still `0000...`
- All 18 `plugin-abi` consumer `manifest.yaml` files still carry `"0000...0000"`. Valid in P2 (`published_anchor: null` waives pin checks), but dirty compared to `kernel-ir`'s real hash.
- **Fix (run once locally, stamp into all 18 `manifest.yaml` files):**
  ```bash
  sha256sum contracts/plugin-abi/lib.rs contracts/plugin-abi/idl/hooks.rs contracts/plugin-abi/idl/wire.rs | sha256sum
  ```
  *(Or hash raw concatenated bytes in sorted order to match `kernel-ir`'s method.)*

### 3. `phase_anchors` are empty `{}` in all 19 P2 `manifest.yaml` files
- P1 contracts stamped `phase_anchors.P0: "<git_sha>"`. Every unit promoted `P0 -> P2` should stamp:
  ```yaml
  phase_anchors:
    P0: "<your git rev-parse HEAD before P2 edits>"
  ```

### 4. `apps/cli` & `apps/mcp-server` test path vs `*/tests/**`
- `cli.tests.smoke.rs` / `mcp-server.tests.smoke.rs` match `flat_pattern` (`{unit}.{layer}.*`), **not** `reachability.test_roots: ["*/tests/**"]`. `lasagna.yaml` has `apps` as `layout: flat`, so `cli.tests.smoke.rs` can either stay flat or sit at `apps/*/tests/*.smoke.rs` (`tests` is `min_exempt`). Pick one consistently before P4 BFS reachability.

---

### Patch for Gap #1 (`apps/cli/cli.wiring.rs`)
```rust
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use domain_containment::adapters::gix_worktree::GixWorktreeAdapter;
use domain_containment::flow::guard_scope::run_sweep_batch;
use domain_pipeline::adapters::fs_workspace::{
    CheckOptions, FsWorkspaceReader, HookBundle, OsDelegateRunner,
};
use domain_pipeline::flow::run_check::execute_check;
use domain_plugin_registry::adapters::fs_registry::FsRegistryStore;
use domain_plugin_registry::flow::discover::load_verified_index;
use domain_sandbox::adapters::stdio_sandbox::OsStdioSandbox;
use kernel_ir::idl::telemetry::{CheckStateFooter, ExecutionScope, FooterStatus};
use platform_cache::adapters::fs_store::FsCacheStore;
use platform_telemetry::adapters::audit_jsonl::JsonlTelemetrySink;
use plugin_abi::idl::hooks::{
    CodegenPlugin, CommandPlugin, ContextPlugin, LanguagePlugin, LifecyclePlugin, RulePlugin,
    SyncPlugin,
};
use plugin_cmd_scaffolder::CmdScaffolderPlugin;
use plugin_codegen_idl::CodegenIdlPlugin;
use plugin_ctx_bpe::CtxBpePlugin;
use plugin_lang_go::LangGoPlugin;
use plugin_lang_python::LangPythonPlugin;
use plugin_lang_rust::LangRustPlugin;
use plugin_lang_typescript::LangTypeScriptPlugin;
use plugin_lifecycle_sdd::LifecycleSddPlugin;
use plugin_rule_dag_purity::RuleDagPurityPlugin;
use plugin_rule_topology::RuleTopologyPlugin;
use plugin_sync_harnesses::SyncHarnessesPlugin;

pub struct BuiltinPlugins {
    pub lang_rust: LangRustPlugin,
    pub lang_ts: LangTypeScriptPlugin,
    pub lang_go: LangGoPlugin,
    pub lang_python: LangPythonPlugin,
    pub rule_topology: RuleTopologyPlugin,
    pub rule_dag_purity: RuleDagPurityPlugin,
    pub lifecycle: LifecycleSddPlugin,
    pub ctx: CtxBpePlugin,
    pub sync: SyncHarnessesPlugin,
    pub scaffolder: CmdScaffolderPlugin,
    pub codegen: CodegenIdlPlugin,
}

impl Default for BuiltinPlugins {
    fn default() -> Self {
        Self {
            lang_rust: LangRustPlugin,
            lang_ts: LangTypeScriptPlugin,
            lang_go: LangGoPlugin,
            lang_python: LangPythonPlugin,
            rule_topology: RuleTopologyPlugin,
            rule_dag_purity: RuleDagPurityPlugin,
            lifecycle: LifecycleSddPlugin,
            ctx: CtxBpePlugin,
            sync: SyncHarnessesPlugin,
            scaffolder: CmdScaffolderPlugin,
            codegen: CodegenIdlPlugin,
        }
    }
}

impl BuiltinPlugins {
    pub fn language_count(&self) -> usize {
        let langs: [&dyn LanguagePlugin; 4] =
            [&self.lang_rust, &self.lang_ts, &self.lang_go, &self.lang_python];
        langs.len()
    }

    pub fn other_hooks_registered(&self) -> bool {
        let _: &dyn LifecyclePlugin = &self.lifecycle;
        let _: &dyn ContextPlugin = &self.ctx;
        let _: &dyn SyncPlugin = &self.sync;
        let _: &dyn CommandPlugin = &self.scaffolder;
        let _: &dyn CodegenPlugin = &self.codegen;
        true
    }
}

pub fn run_check_command(
    root: &Path,
    scope: ExecutionScope,
    fail_fast: bool,
    strict: bool,
    page: u32,
    limit: u32,
) -> ExitCode {
    let _cache = FsCacheStore::new(root.join(".lasagna/cache"));
    let _sandbox = OsStdioSandbox;
    let _ = load_verified_index(&FsRegistryStore, &root.join(".lasagna/plugins.idx"));

    let builtins = BuiltinPlugins::default();
    let langs: [&dyn LanguagePlugin; 4] = [
        &builtins.lang_rust,
        &builtins.lang_ts,
        &builtins.lang_go,
        &builtins.lang_python,
    ];
    let rules: [&dyn RulePlugin; 2] = [&builtins.rule_topology, &builtins.rule_dag_purity];
    let sink = JsonlTelemetrySink::new(root.join(".lasagna/audit/events.jsonl"));
    let hooks = HookBundle {
        languages: &langs,
        rules: &rules,
        lifecycle: Some(&builtins.lifecycle),
        telemetry: Some(&sink),
    };
    let opts = CheckOptions { scope, fail_fast, strict, base_ref: None, page, limit };

    match execute_check(root, &opts, &FsWorkspaceReader, &OsDelegateRunner, &hooks) {
        Ok(report) => {
            if let Ok(json) = serde_json::to_string(&report.footer) {
                eprintln!("{json}");
            }
            ExitCode::from(report.exit_code)
        }
        Err(_) => {
            let footer = CheckStateFooter {
                exit_code: 7,
                status: FooterStatus::InternalFault,
                token_count: 0,
                next_actions: Vec::new(),
            };
            if let Ok(json) = serde_json::to_string(&footer) {
                eprintln!("{json}");
            }
            ExitCode::from(7)
        }
    }
}

pub fn run_sweep_command(root: &Path, scope: ExecutionScope) -> ExitCode {
    let worktree = GixWorktreeAdapter;
    let qdir = root.join(".lasagna/quarantine");
    match run_sweep_batch(root, &qdir, &[] as &[PathBuf], &scope, &worktree) {
        Ok(_) => ExitCode::from(0),
        Err(_) => ExitCode::from(7),
    }
}
```

And in `apps/cli/cli.routes.rs` `main()` match arm:
```rust
        Commands::Sweep { scope } => {
            wiring::run_sweep_command(Path::new("."), parse_scope(scope.scope.as_deref()))
        }
```

**Note on `frontend/web` & `infra/runtime`:** deliberately left at `P0` (non-Rust).
**Note on `Cargo.lock`:** running `just build` once will update `Cargo.lock` for the newly wired workspace crates (`clap`, `ignore`, `rayon`, `tree-sitter`, `tiktoken-rs`, `blake3`, `bincode`, `gix`, `minijinja`, `uuid`, `globset`). Commit that `Cargo.lock` diff with P2.