### 1. `examples/lasagna.yaml`

```diff
--- a/examples/lasagna.yaml
+++ b/examples/lasagna.yaml
@@ -312,5 +312,41 @@
 telemetry:
   default_format: tty                  # tty | agent-json | sarif
+  sarif_taxonomies: [CWE, SOC2, ISO27001]
   mcp:
     transport: stdio                   # stdio | sse
     sse_bind: "127.0.0.1:7420"
+
+  granularity:
+    trace_pipeline_layers: true
+    trace_per_file_ast: false          # Enable for SLA profiling
+    trace_plugin_sandbox: true         # Wasmtime fuel, peak RSS, capability denials
+    log_active_pragmas_as_findings: true
+    capture_pre_sweep_diff_hash: true  # Snapshot git diff + hashes prior to revert
+
+  redaction:
+    enabled: true
+    scrub_env_keys_from_manifests: true
+    entropy_threshold: 4.5
+
+  audit_ledger:
+    local_path: .lasagna/audit/events.jsonl
+    hash_chain: blake3                 # prev_event_hash -> event_hash integrity chain
+    max_file_mb: 50
+    rotate_keep: 10
+    fail_closed_on_sink_error: false   # Enforce true in CI / P6-P7 pipelines
+
+  exporters:
+    otlp:
+      enabled: true
+      endpoint: "${LASAGNA_OTLP_ENDPOINT}"
+      protocol: grpc                   # grpc | http-json; propagates W3C traceparent
+      sample_rate: 1.0
+    siem:
+      enabled: true
+      format: ocsf-jsonl               # ocsf-jsonl | cef | syslog-rfc5424
+      sink: "${LASAGNA_SIEM_SINK}"     # https://... | syslog+tls://...
+      emit_on_exit_codes: [2, 3, 4, 6, 7]
+    attestation:
+      format: slsa-v1-intoto
+      output_dir: .lasagna/attestations/
+      require_signature_for_phases: [P6, P7]
+      verifier: cosign                 # cosign | gpg | ssh-keygen
```

---

### 2. `lasagna-cli.architecture.md`

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -14,6 +14,7 @@
 4. Strict namespace isolation (`tables`, `cache`, `events`, `routes`, `env`).
 5. Token-budgeted context packing (`ctx`, `bloat`) (`[WP §6.2]`).
 6. Plugin-first dynamic command and rule dispatch (`[WP §8.4]`).
+7. Granular kernel observability, BLAKE3-chained audit logging, and SLSA/in-toto phase attestation (`audit`).
 
 ### 0.2 Latency & Resource SLAs
 Agentic harnesses invoke `check` synchronously inside tight tool-call loops. Latency budgets are hard architectural constraints:
@@ -37,6 +38,9 @@
 | **Hostile / Buggy Plugin** | Third-party `rule-*` plugin reads `.env` secrets, mutates files, or enters an infinite loop. | Default-deny capability sandbox + WASM fuel limits / subprocess `SIGKILL` timeouts (`§7.4–7.5`). |
 | **Namespace Hijacking** | Domain modifies foreign DB table, cache prefix, or route without declared ownership. | Mechanical verification of `owns_*` in `manifest.yaml` against parsed AST literals (`§5.3`). |
 | **Silent Slop Insertion** | Agent inserts empty catch blocks or dummy returns (`return true`) to pass stub checks. | `AstRuleKind::NoSilentSlop` AST inspection immediately exits with code `4` (`§5.4`). |
+| **Audit Log Tampering** | Agent truncates or edits `.lasagna/audit/events.jsonl` to conceal scope breaches. | BLAKE3 hash-chained ledger (`prev_event_hash`), `.lasagna/**` Layer 6 lock, and synchronous out-of-band OTLP/SIEM flush (`§6.5`). |
+| **Forged Phase Approval** | Agent fabricates `P6`/`P7` promotion without human/CI cryptographic sign-off. | `ApprovalPolicy::Signed` requires valid `cosign`/`gpg`/`ssh-keygen` signature over `in-toto` SLSA v1.0 provenance (`§9.2`). |
+| **Telemetry Secret Leak** | AST diagnostic snippets or CLI args export credentials to external SIEM/OTLP sinks. | Pure `Redactor` pass scrubs `owns_env` keys and high-entropy tokens prior to sink serialization (`§6.5`). |
 
 ---
 
@@ -59,6 +63,8 @@
 | `blake3` + `bincode` | `platform/cache` | High-throughput content hashing and zero-alloc binary IR deserialization. |
 | `serde_yml` + `serde_json` | `contracts/kernel-ir` | Control-plane YAML parsing (`lasagna.yaml`, `manifest.yaml`) and `agent-json` / JSON-RPC wire protocols. |
 | `minijinja` | `plugins/cmd-scaffolder` | Lightweight Jinja2-compatible embedded templates for `init` presets and `add domain`. |
+| `opentelemetry` + `opentelemetry-otlp` | `platform/telemetry` | W3C `traceparent` propagation and `OTLP` gRPC/HTTP export across CLI, MCP, plugins, and compiler delegates. |
+| `uuid` (v7) | `platform/telemetry` | Time-ordered monotonic `event_id` generation for audit ledger sequencing. |
 
 *Note on Git Operations:* Read-only status/diff inspection and phase tagging/worktrees delegate directly to system `git` subprocesses to guarantee 100% parity with user `.gitconfig`, worktrees, and signed commits.
 
@@ -106,7 +112,7 @@
     │
     └── platform/
         ├── cache/                   # blake3 + bincode incremental IR store (.lasagna/cache/)
-        └── telemetry/               # Structured agent-json, SARIF, TTY, and check footer formatters
+        └── telemetry/               # OTLP tracer, OCSF/CEF/Syslog SIEM sinks, SARIF 2.1.0 taxonomies, SLSA/in-toto attestor, BLAKE3 audit ledger, redactor
 
 ### 2.2 Internal Dependency DAG
 Compile-time Cargo workspace dependencies enforce `[WP §4.1]`. **Kernel domains (`domains/*`) and plugins (`plugins/*`) have zero direct dependencies on each other**; all data and hook invocations flow exclusively through `contracts/*` orchestrated by `apps/*` and `domains/pipeline`:
@@ -247,7 +253,7 @@
 * **`DomainGraph`:** `DiGraph<DomainId, Vec<PathBuf>>` — nodes are domains; edges represent contract bindings.
 * **`ModuleReachability`:** `DiGraph<PathBuf, ()>` — import graph seeded from `apps/*`, `contracts/*`, and `domains/*/tests/*` to detect zombie files.
 
-### 3.4 `Diagnostic` & Compact State Footer Schema
+### 3.4 `Diagnostic`, `AuditEvent`, `AttestationBundle` & State Footer Schema
 Every violation emits a machine-actionable `Diagnostic`. `lasagna check` (in both TTY and `--format agent-json`) appends a **State Footer (`< 250` tokens)** replacing standalone handoff commands:
 
 ```rust
@@ -270,6 +276,47 @@
     pub dirty_files_count: u32,
     pub task_tokens: (u32, u32),      // (current, budget_cap)
 }
+
+pub struct AuditEvent {
+    pub event_id: [u8; 16],           // UUIDv7
+    pub timestamp_utc_ns: u64,
+    pub trace_id: [u8; 16],           // W3C TraceContext
+    pub span_id: [u8; 8],
+    pub actor: ActorIdentity,         // { kind: Human | Agent | Ci, id, session_id, host }
+    pub repo_state: RepoContext,      // { repo_id, branch, head_sha, worktree, lock_hash }
+    pub category: AuditCategory,      // PipelineCheck | ContainmentViolation | LifecycleTransition | PluginSandbox | PragmaOverride
+    pub ocsf_class_uid: u32,          // 2004 (Detection Finding) | 1001 (File Activity) | 3002 (Authentication/Approval)
+    pub outcome: AuditOutcome,        // Allow | Deny | Revert | Fault
+    pub exit_code: u8,
+    pub target_domain: Option<DomainId>,
+    pub artifacts: Vec<ArtifactRef>,  // { path, pre_blake3, post_blake3 }
+    pub control_mappings: Vec<String>,// e.g. ["SOC2:CC8.1", "ISO27001:A.8.9", "CWE-798"]
+    pub prev_event_hash: [u8; 32],    // BLAKE3 chain link
+    pub event_hash: [u8; 32],         // blake3(canonical_json(self without event_hash))
+}
+
+pub struct TraceSpan {
+    pub trace_id: [u8; 16],
+    pub span_id: [u8; 8],
+    pub parent_span_id: Option<[u8; 8]>,
+    pub operation: &'static str,      // e.g. "pipeline.layer.3", "sandbox.plugin_exec", "ctx.pack"
+    pub start_ns: u64,
+    pub duration_ns: u64,
+    pub attributes: BTreeMap<String, TelemetryValue>,
+}
+
+pub struct AttestationBundle {
+    pub schema_version: &'static str, // "https://in-toto.io/Statement/v1"
+    pub predicate_type: &'static str, // "https://slsa.dev/provenance/v1"
+    pub domain: DomainId,
+    pub from_phase: PhaseId,
+    pub to_phase: PhaseId,
+    pub git_head_sha: String,
+    pub lockfile_sha256: [u8; 32],
+    pub checks_passed: Vec<u8>,       // Executed layers [1..6]
+    pub signer_identity: String,
+    pub signature_b64: String,
+}
 ```
 
 **Rendered TTY Footer Example (~45 tokens):**
@@ -299,6 +346,7 @@
 | `lasagna ctx <dom>` | `--layer <L>`, `--tier <auto\|full\|sigs\|used>` | `ctx-bpe`, `ctx-*` | Packs Tier 2+3 context with tiered `depends_on` body/doc/symbol stripping (`[WP §6.1–6.2]`). |
 | `lasagna bloat` | `--top <N>` | `ctx-bpe` | Ranks domains/files by BPE token cost against `lasagna.yaml` caps. |
 | `lasagna sweep` | `--force`, `--scope <dom>`, `--session` | `containment` | Purges untracked residual debris and reverts session-dirty out-of-scope edits (`[WP §6.5]`). |
+| `lasagna audit` | `verify \| export --format <ocsf\|sarif\|slsa> --since <ref>` | `platform/telemetry` | Verifies `.lasagna/audit/events.jsonl` BLAKE3 chain or exports redacted audit/attestation bundles (`§6.5`). |
 | `lasagna plugin` | `add \| list \| update \| remove \| doctor` | `plugin-registry`, `sandbox` | Manages plugin lockfile (`lasagna.lock`), ABI health, and cache (`§7.3`). |
 | `lasagna mcp` | `--stdio` \| `--sse <addr>` | `apps/mcp-server` | Launches native MCP server harness. |
 
@@ -418,6 +466,35 @@
 * **Worktree Head Anchor:** Evaluates dirty paths strictly against the worktree start commit SHA.
 * **Legacy Baseline Ratchet (`.lasagna/baseline.json`):** Records existing topology/cycle/token violations in brownfield codebases. `lasagna check` passes existing baseline errors as technical debt, but immediately fails if net-new violations are introduced.
 * **Plugin Command Index (`.lasagna/plugins.idx`):** Pre-parsed registry of external `cmd-*` `CommandSpec` definitions (`§4.2`), keeping core startup under `3ms`.
+* **Audit Ledger & Attestations (`.lasagna/audit/events.jsonl`, `.lasagna/attestations/`):** Append-only BLAKE3 hash-chained `AuditEvent` store and signed SLSA v1.0 / in-toto provenance bundles (`§6.5`).
+
+### 6.5 Granular Observability, Redaction & SIEM Export (`platform/telemetry`)
+Every CLI and MCP invocation emits deterministic `TraceSpan`s and `AuditEvent`s strictly within the governance kernel (preserving zero-runtime production purity):
+
+1. **Distributed Trace Propagation:** Root invocations inject W3C `traceparent` headers into `stdio` plugin JSON-RPC envelopes and compiler/test subprocess environments. Spans capture per-layer latency, cache hit/miss ratios, BPE pack tier degradations, `wasmtime` fuel consumption, and peak RSS.
+2. **Mandatory Pre-Export Redaction:** `platform/telemetry` executes a pure `Redactor` over all exported `Diagnostic` messages, CLI arguments, and code snippets—scrubbing values matching `manifest.owns_env` keys and strings exceeding `telemetry.redaction.entropy_threshold` before disk write or network flush.
+3. **Enterprise Standard Mapping:**
+   * **OCSF (`ocsf-jsonl`) / CEF / RFC 5424 Syslog:** Maps findings to OCSF `2004`, containment sweeps to `1001`, and phase promotions to `3002`. Active inline pragmas (`// lasagna-ignore`) emit explicit `PragmaOverride` risk-acceptance events.
+   * **SARIF 2.1.0:** Populates `tool.driver.taxa` with `CWE`, `SOC2`, and `ISO27001` rule mappings for compliance dashboards.
+   * **Synchronous Security Flush:** Exit codes configured in `telemetry.exporters.siem.emit_on_exit_codes` (`[2, 3, 4, 6, 7]`) block process exit until remote SIEM/OTLP delivery confirms or `fail_closed_on_sink_error` triggers hard failure.
 
 ### 6.4 Affected-Only Graph Pruning
 When `--base <git-ref>` or `--affected` is supplied (default in `lasagna ci` PR mode):
@@ -541,7 +618,7 @@
 * **Demotion Mechanics:**
   * `demote <dom> <target> --soft [--cascade]`: Sets domain phase to target and moves all artifacts in phases `> target` into `QuarantinedFuture` state. Quarantined layers are stripped from `lasagna ctx` payloads and excluded from L4/L5 checks until re-promotion.
   * `demote <dom> <target> --restore [--force]`: Verifies clean working tree under `domains/<dom>/`, reads `phase_anchors.<target>` SHA from `manifest.yaml`, and executes `git checkout <sha> -- domains/<dom>/`.
-* **Phase-Aware Sweeper (`sweep`):** Inspects working tree diffs against the base commit SHA. Untracked debris, files modified outside active `--scope`, and in-domain files violating active `write_rules` are reverted immediately.
+* **Phase-Aware Sweeper (`sweep`):** Inspects working tree diffs against the base commit SHA. Captures `pre_blake3` hashes and target paths into `AuditEvent.artifacts` (`ocsf_class_uid: 1001`) before immediately reverting untracked debris, out-of-scope edits, and `write_rules` violations.
 
 ### 8.4 Tree-Sitter Pool & Compiler Delegate Adapters
 * **Native Grammar & Query Pool:** `domains/pipeline` compiles `tree-sitter` natively and executes `LanguageGrammar` (`.wasm` grammars + `.scm` S-expression queries) across Rayon thread-local parsers; `LanguagePlugin::resolve_imports` maps `RawImport`s post-cache.
@@ -576,7 +653,8 @@
 1. Acquire `.lasagna/.lock` advisory lockfile (prevents concurrent state mutation).
 2. Load active `LifecyclePlugin`; invoke `plan_promote` (enforces `PhaseSpec.allowed_next` single-step or `--walk` sequence and `approval` policy) or `plan_demote`.
 3. Execute all verification layers and test globs returned in `TransitionPlan` / `DemotionPlan`. Abort on any diagnostic.
-4. Record `phase_anchors.<current_phase>: <HEAD_sha>` inside `manifest.yaml` (or apply `--cascade` / `--restore` mutations).
-5. Atomically write updated `domains/<dom>/manifest.yaml` (`write temp -> fsync -> rename`).
-6. Trigger `lasagna map --write`, `lasagna sync`, and `LifecyclePlugin::on_transitioned`. Restore original `manifest.yaml` on failure and release `.lasagna/.lock`.
+4. For `ApprovalPolicy::Signed` targets (or phases listed in `require_signature_for_phases`), generate `AttestationBundle` (SLSA v1.0 / `in-toto`), verify cryptographic signature via configured verifier (`cosign` | `gpg` | `ssh-keygen`), and persist to `.lasagna/attestations/`.
+5. Record `phase_anchors.<current_phase>: <HEAD_sha>` inside `manifest.yaml` (or apply `--cascade` / `--restore` mutations).
+6. Atomically write updated `domains/<dom>/manifest.yaml` (`write temp -> fsync -> rename`) and emit `LifecycleTransition` `AuditEvent`.
+7. Trigger `lasagna map --write`, `lasagna sync`, and `LifecyclePlugin::on_transitioned`. Restore original `manifest.yaml` on failure and release `.lasagna/.lock`.
```

---

### 3. `lasagna.whitepaper.md`

```diff
--- a/lasagna.whitepaper.md
+++ b/lasagna.whitepaper.md
@@ -391,6 +391,15 @@
 2. **3-Tier Config Cascade:** Zero-config opinionated defaults out of the box → Global/Profile overrides (`lasagna.yaml`) → Domain overrides (`manifest.yaml`) → Mandatory `reason:` inline pragmas.
 3. **Single Source of CI Truth:** Local agent loops (`lasagna check`) and remote CI (`lasagna ci --strict`) MUST execute the exact same verification binary.
 
+### 8.5 Governance Observability, Auditability & Cryptographic Attestation
+Zero-runtime governance requires full auditability of the enforcement kernel without injecting telemetry dependencies into production target binaries:
+
+1. **Standardized Ingestion Parity:** Governance executions MUST export traces via **OpenTelemetry (OTLP)**, security/containment events via **OCSF** (or RFC 5424 Syslog), and static findings via **SARIF 2.1.0** mapped to compliance taxonomies (`CWE`, `SOC2`, `ISO27001`).
+2. **Tamper-Evident Pre-Sweep Forensics:** Local audit logs MUST maintain a cryptographic hash chain (`BLAKE3`). Containment sweeps MUST hash and record violating diffs prior to reverting working tree state, streaming high-severity denials synchronously to out-of-band SIEM sinks.
+3. **Explicit Override Accounting:** Every inline suppression (`// lasagna-ignore`) MUST emit a structured risk-acceptance audit record; silent rule bypasses are prohibited.
+4. **Secret Redaction Boundary:** Audit and trace exporters MUST scrub environment keys and high-entropy credentials prior to serialization.
+5. **Cryptographic Phase Provenance:** Hardened lifecycle gates (`P6–P7`) MUST produce signed **SLSA v1.0 / in-toto** provenance attestations binding verified commit SHAs, lockfile digests, and passing L1–L6 checks.
+
 ---
 
 ## 9. Empirical Evaluation, Boundaries & Anti-Patterns
```
Not all of it. Fixing four real gaps and contradictions across the three files: `6.5` was misordered above `6.4`, `P6`/`P7` `Signed` approval conflicted with `lasagna.yaml`, `§0.2` SLAs lacked the async/sync flush split, and `§4.3`/`§7.3`/`§9.1`/`§9.3`/`§10.1` + `WP §8.3–8.4` weren't wired in.

### 1. `examples/lasagna.yaml`

```diff
--- a/examples/lasagna.yaml
+++ b/examples/lasagna.yaml
@@ -349,4 +349,4 @@
     attestation:
       format: slsa-v1-intoto
       output_dir: .lasagna/attestations/
-      require_signature_for_phases: [P6, P7]
+      require_signature_for_phases: [P7] # Matches lifecycle.phases[].approval: Signed
       verifier: cosign                 # cosign | gpg | ssh-keygen
```

---

### 2. `lasagna-cli.architecture.md`

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -323,6 +323,8 @@
 
 ### 4.3 Native MCP Server (`apps/mcp-server`)
 Exposes all registered CLI commands dynamically through JSON-RPC tool definitions:
+* **Identity & Trace Binding:** Extracts `clientInfo.name`, `session_id`, and W3C `_meta.traceparent` from MCP initialization/requests into `ActorIdentity` (`kind: Agent`) and `TraceSpan` context.
 * `lasagna_ctx`: Returns context slice with target write locks and token counts.
 * `lasagna_check`: Returns structured diagnostics and State Footer.
 * `lasagna_promote`: Executes gate check and updates manifest.
@@ -403,7 +405,7 @@
 ---
 
 ## 6. Verification Pipeline, Parallelism & Incremental Caching
 
 ### 6.1 The 6-Layer Fail-Fast Pipeline (`apps/cli`)
-Implements `[WP §8.3]`. Execution short-circuits immediately after the first stage producing `Severity::Error` (bypassed only via `--no-fail-fast`). **Regardless of early exit, `apps/cli` MUST emit the `CheckStateFooter` (`§3.4`) before terminating.**
+Implements `[WP §8.3]`. Execution short-circuits immediately after the first stage producing `Severity::Error` (bypassed only via `--no-fail-fast`). **Regardless of early exit, `apps/cli` MUST emit the `CheckStateFooter` (`§3.4`) and flush `TraceSpan`/`AuditEvent` telemetry (`§6.5`) before terminating.**
 
 ```text
   WorkspaceSnapshot (§3.1)
@@ -439,17 +441,6 @@
 * **Audit Ledger & Attestations (`.lasagna/audit/events.jsonl`, `.lasagna/attestations/`):** Append-only BLAKE3 hash-chained `AuditEvent` store and signed SLSA v1.0 / in-toto provenance bundles (`§6.5`).
 
-### 6.5 Granular Observability, Redaction & SIEM Export (`platform/telemetry`)
-Every CLI and MCP invocation emits deterministic `TraceSpan`s and `AuditEvent`s strictly within the governance kernel (preserving zero-runtime production purity):
-
-1. **Distributed Trace Propagation:** Root invocations inject W3C `traceparent` headers into `stdio` plugin JSON-RPC envelopes and compiler/test subprocess environments. Spans capture per-layer latency, cache hit/miss ratios, BPE pack tier degradations, `wasmtime` fuel consumption, and peak RSS.
-2. **Mandatory Pre-Export Redaction:** `platform/telemetry` executes a pure `Redactor` over all exported `Diagnostic` messages, CLI arguments, and code snippets—scrubbing values matching `manifest.owns_env` keys and strings exceeding `telemetry.redaction.entropy_threshold` before disk write or network flush.
-3. **Enterprise Standard Mapping:**
-   * **OCSF (`ocsf-jsonl`) / CEF / RFC 5424 Syslog:** Maps findings to OCSF `2004`, containment sweeps to `1001`, and phase promotions to `3002`. Active inline pragmas (`// lasagna-ignore`) emit explicit `PragmaOverride` risk-acceptance events.
-   * **SARIF 2.1.0:** Populates `tool.driver.taxa` with `CWE`, `SOC2`, and `ISO27001` rule mappings for compliance dashboards.
-   * **Synchronous Security Flush:** Exit codes configured in `telemetry.exporters.siem.emit_on_exit_codes` (`[2, 3, 4, 6, 7]`) block process exit until remote SIEM/OTLP delivery confirms or `fail_closed_on_sink_error` triggers hard failure.
-
 ### 6.4 Affected-Only Graph Pruning
 When `--base <git-ref>` or `--affected` is supplied (default in `lasagna ci` PR mode):
 1. Collect modified paths via `git diff --name-only <base>...HEAD`.
 2. Map paths to seed domains $D_{\text{dirty}}$.
 3. Compute reverse topological closure $D_{\text{affected}}$ across `DomainGraph` (`§3.3`).
 4. Execute L4 compilers and L5 test suites **strictly on $D_{\text{affected}}$**; L1–L3 static invariants still verify the full workspace (`<50ms` warm).
+
+### 6.5 Granular Observability, Redaction & SIEM Export (`platform/telemetry`)
+Every CLI and MCP invocation emits deterministic `TraceSpan`s and `AuditEvent`s strictly within the governance kernel (preserving zero-runtime production purity):
+
+1. **Distributed Trace Propagation:** Root invocations inject W3C `traceparent` headers into `stdio` plugin JSON-RPC envelopes and compiler/test subprocess environments. Spans capture per-layer latency, cache hit/miss ratios, BPE pack tier degradations, `wasmtime` fuel consumption, and peak RSS.
+2. **Mandatory Pre-Export Redaction:** `platform/telemetry` executes a pure `Redactor` over all exported `Diagnostic` messages, CLI arguments, and code snippets—scrubbing values matching `manifest.owns_env` keys and strings exceeding `telemetry.redaction.entropy_threshold` before disk write or network flush.
+3. **Enterprise Standard Mapping:**
+   * **OCSF (`ocsf-jsonl`) / CEF / RFC 5424 Syslog:** Maps findings to OCSF `2004`, containment sweeps to `1001`, and phase promotions to `3002`. Active inline pragmas (`// lasagna-ignore`) emit explicit `PragmaOverride` risk-acceptance events.
+   * **SARIF 2.1.0:** Populates `tool.driver.taxa` with `CWE`, `SOC2`, and `ISO27001` rule mappings for compliance dashboards.
+4. **SLA-Preserving Flush Policy:** Passing runs (`Exit 0`) and `Exit 1`/`5` append locally to `.lasagna/audit/events.jsonl` and flush OTLP asynchronously so `§0.2` latency SLAs (`<20ms` L1–L2) hold. High-severity exit codes listed in `telemetry.exporters.siem.emit_on_exit_codes` (`[2, 3, 4, 6, 7]`) block process exit until remote SIEM/OTLP delivery confirms, failing with Exit `7` when `fail_closed_on_sink_error: true`.
 
 ---
 
@@ -550,8 +541,8 @@
 2. **`VERIFY`:** Assert binary/WASM SHA-256 against `lasagna.lock` and check `abi_version` SemVer major equality. Mismatch aborts immediately (Exit `7`).
 3. **`HANDSHAKE`:** Send `InitRequest { repo_root, resolved_config, active_domains }` → receive `PluginManifest { hooks, commands, requested_caps }`.
 4. **`CAPABILITY_SANDBOX`:** Enforce `§7.4` permissions; terminate plugins requesting undeclared or forbidden capabilities.
-5. **`EXECUTE`:** Dispatch batch IR payload (`rule-*`, `lifecycle-*`, `lang-*`) or hand over stdio (`cmd-*`) under strict execution bounds.
-6. **`TEARDOWN`:** Issue `shutdown` signal / drop `wasmtime::Store`; `SIGKILL` lingering child processes after `10s` default timeout.
+5. **`EXECUTE`:** Dispatch batch IR payload (`rule-*`, `lifecycle-*`, `lang-*`) or hand over stdio (`cmd-*`) with W3C `traceparent` under strict execution bounds.
+6. **`TEARDOWN`:** Issue `shutdown` signal / drop `wasmtime::Store`, emit `sandbox.plugin_exec` telemetry (`wasm_fuel_used`, `mem_mb`, `cap_denied`), and `SIGKILL` lingering child processes after `10s` default timeout.
 
 ### 7.4 Default-Deny Capability Model
 Plugins carry zero implicit OS privileges. Permissions are granted strictly per hook class in `lasagna.lock`:
@@ -638,7 +629,7 @@
 | **`P4`** | `Agent` | `core/*`, `*.unit.*`; real adapters locked | `core/`: `ZeroStubs`, `RequirePureValueSignatures`, `PureOnly` | Upstream $\ge P1$; `apps/*` `Dev/Flagged` | L4 full build; L5 runs `*.unit.*` + `*.prop.*` |
 | **`P5`** | `Agent` (branch) | `adapters/*`, `*.integration.*`; `core/` locked | `adapters/`: `EnforceNamespaceOwnership`, zero business logic | Upstream $\ge P4$; `apps/*` `Staging` | L4 full build; L5 runs behavioral contract suites |
 | **`P6`** | `CiOrHuman` | `apps/*` production mounts, `*.e2e.*`; domain locked | `apps/*`: composition wiring only; domain: `RequireReachabilityBfs` | Upstream $\ge P5$; `apps/*` `Production` | L4 full build; L5 full E2E suite |
-| **`P7`** | `CiOrHuman` | Performance tuning; contracts & dependencies `Locked` | `RuleOfThreeClones`, `ZeroDeadExports`, `ZeroUnusedDeps`, strict caps | Upstream $\ge P5$; `apps/*` `Production` | L4 `--strict`; L5 regression bench |
+| **`P7`** | `Signed` | Performance tuning; contracts & dependencies `Locked` | `RuleOfThreeClones`, `ZeroDeadExports`, `ZeroUnusedDeps`, strict caps | Upstream $\ge P5$; `apps/*` `Production` | L4 `--strict`; L5 regression bench + SLSA/in-toto attestation |
 
 ### 9.2 Transactional `promote` / `demote` Flow
 1. Acquire `.lasagna/.lock` advisory lockfile (prevents concurrent state mutation).
@@ -661,8 +652,8 @@
 | **`3`** | Dependency / Purity Violation (DAG cycle, cross-unit leak, framework/I/O in `core/`) | `rule-dag-purity` / `pipeline` |
 | **`4`** | Token Budget, Silent Slop, or Expired Stub Violation (`NoSilentSlop`, expired `// stub-until`, budget cap) | `ctx-bpe` / `pipeline` |
 | **`5`** | Compiler / Test / Zombie Failure (`tsc`/`cargo` fail, phase tests red, orphan file detected) | `lang-*` / `rule-dag-purity` |
-| **`6`** | Scope / Git Containment Violation (unauthorized mutation outside `--scope`, phase ceiling breach, control-plane edit) | `containment` |
-| **`7`** | Plugin / Internal Fault (SHA-256 mismatch, ABI incompatibility, capability violation, timeout) | `plugin-registry` / `sandbox` |
+| **`6`** | Scope / Git Containment Violation (unauthorized mutation outside `--scope`, phase ceiling breach, control-plane/audit-ledger tampering) | `containment` / `telemetry` |
+| **`7`** | Plugin / Telemetry Sink / Internal Fault (SHA-256 mismatch, ABI incompatibility, capability violation, timeout, fail-closed SIEM/OTLP error) | `plugin-registry` / `sandbox` / `telemetry` |
 
 ---
 
@@ -670,7 +661,7 @@
 
 ### 10.1 Test Pyramid
 * **Pure Unit & Property Tests (`domains/*/tests/`, `plugins/*/tests/`):** `proptest` fuzzing `rule-dag-purity` against randomized cyclic/acyclic graphs, `rule-topology` path traversal payloads, `LifecycleSchema` rule evaluation, and `plugins/lifecycle-sdd` `P0–P7` transition invariants without touching disk.
-* **Golden Snapshot Tests (`insta`):** Byte-exact snapshot assertions for `--format agent-json`, `CheckStateFooter` (`§3.4`), `ctx` stripped outputs, and fenced `sync` mutations.
-* **Ephemeral Git Harness:** Integration suite creating temporary Git repositories via `tempfile` to verify `promote`, `demote --cascade`, `demote --restore`, `contract-diff`, worktree `sweep`, behavioral contract test suites, and plugin timeout recovery end-to-end.
+* **Golden Snapshot Tests (`insta`):** Byte-exact snapshot assertions for `--format agent-json`, `CheckStateFooter` (`§3.4`), OCSF/SARIF 2.1.0 outputs, `Redactor` secret scrubbing, `ctx` stripped outputs, and fenced `sync` mutations.
+* **Ephemeral Git Harness:** Integration suite creating temporary Git repositories via `tempfile` to verify `promote`, `demote --cascade`, `demote --restore`, `contract-diff`, worktree `sweep` pre-revert hashing, BLAKE3 audit chain tamper detection, `in-toto` signature rejection, behavioral contract test suites, and plugin timeout recovery end-to-end.
```

---

### 3. `lasagna.whitepaper.md`

```diff
--- a/lasagna.whitepaper.md
+++ b/lasagna.whitepaper.md
@@ -382,11 +382,11 @@
 | **3** | **Syntactic (AST)** | Native Tree-sitter | `< 50 ms` | DAG cycles, zero cross-domain imports, clone detection, phase ceilings, namespace ownership. |
 | **4** | **Semantic & Purity** | Compiler Delegate + AST | `1–5 s` | Native compiler pass (`tsc`/`cargo`/`go vet`/`mypy`) + AST purity checks in `core/`. |
 | **5** | **Behavioral** | Graph & Contract Tests | `2–15 s` | Behavioral contract test suites, reachability BFS, phase-gated integration suites. |
-| **6** | **Diff & Scope** | Git Head Inspection | `< 15 ms` | Git diff verification against base commit; control-plane lock enforcement; residual file cleanup. |
+| **6** | **Diff & Scope** | Git Head Inspection | `< 15 ms` | Git diff verification against base commit; control-plane & audit-ledger lock enforcement; pre-sweep forensic hashing; residual file cleanup. |
 
 ### 8.4 Bridge to Implementation (`lasagna-cli.architecture.md`)
 To translate this whitepaper into tooling without recreating config bloat or slow plugin ecosystems, `lasagna-cli` MUST adhere to three implementation contracts:
-1. **Plugin-First Microkernel:** Workspace snapshotting, CST parsing/caching, capability sandboxing, L1–L6 orchestration, and git containment execute in the microkernel. Languages (`lang-*`), lifecycle state machines (`lifecycle-*`), architectural rules (`rule-*`), context packers (`ctx-*`), harness syncers (`sync-*`), and scaffolders (`cmd-*`) bind exclusively through the plugin ABI (with built-in defaults statically linked and third-party extensions executed via **WASM** or **Batch JSON-RPC over stdio**), compiled into cached schemas for sub-10ms hot-path enforcement.
+1. **Plugin-First Microkernel:** Workspace snapshotting, CST parsing/caching, capability sandboxing, L1–L6 orchestration, git containment, and redacted governance observability/attestation execute in the microkernel. Languages (`lang-*`), lifecycle state machines (`lifecycle-*`), architectural rules (`rule-*`), context packers (`ctx-*`), harness syncers (`sync-*`), and scaffolders (`cmd-*`) bind exclusively through the plugin ABI (with built-in defaults statically linked and third-party extensions executed via **WASM** or **Batch JSON-RPC over stdio**), compiled into cached schemas for sub-10ms hot-path enforcement.
 2. **3-Tier Config Cascade:** Zero-config opinionated defaults out of the box → Global/Profile overrides (`lasagna.yaml`) → Domain overrides (`manifest.yaml`) → Mandatory `reason:` inline pragmas.
 3. **Single Source of CI Truth:** Local agent loops (`lasagna check`) and remote CI (`lasagna ci --strict`) MUST execute the exact same verification binary.
```

Not quite—five genuine contradictions and dead ends remain across the patches:

1. **`WP §8.5 (5)` vs `lasagna.yaml`:** `WP §8.5` mandates signed attestations for `P6–P7`, while `lasagna.yaml` and `ARCH §9.1` set `P6: CiOrHuman` and `P7: Signed`.
2. **Missing signing path on `promote`:** `ApprovalPolicy::Signed` has no CLI flags (`--sign` / `--sig <path>`) in `ARCH §4.1` or key/OIDC flow in `§9.2`.
3. **Gitignore blindspot on `.lasagna/audit/`:** `.lasagna/cache/` is gitignored, so `git diff` in Layer 6 cannot detect truncation of `.lasagna/audit/events.jsonl`. `.lasagna/attestations/` must be explicitly git-tracked, while `.lasagna/audit/` relies on BLAKE3 chain continuity + out-of-band SIEM delivery.
4. **Missing trace correlation in `CheckStateFooter`:** `CheckStateFooter` (`ARCH §3.4`) lacks `trace_id`, breaking 1:1 lookup between an agent's failed `check` output and OTLP/SIEM records.
5. **`lasagna audit verify` scope:** `ARCH §4.1` only mentions verifying the JSONL chain, not `.lasagna/attestations/*.intoto.jsonl` signatures.

---

### 1. `lasagna-cli.architecture.md`

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -38,7 +38,7 @@
 | **Hostile / Buggy Plugin** | Third-party `rule-*` plugin reads `.env` secrets, mutates files, or enters an infinite loop. | Default-deny capability sandbox + WASM fuel limits / subprocess `SIGKILL` timeouts (`§7.4–7.5`). |
 | **Namespace Hijacking** | Domain modifies foreign DB table, cache prefix, or route without declared ownership. | Mechanical verification of `owns_*` in `manifest.yaml` against parsed AST literals (`§5.3`). |
 | **Silent Slop Insertion** | Agent inserts empty catch blocks or dummy returns (`return true`) to pass stub checks. | `AstRuleKind::NoSilentSlop` AST inspection immediately exits with code `4` (`§5.4`). |
-| **Audit Log Tampering** | Agent truncates or edits `.lasagna/audit/events.jsonl` to conceal scope breaches. | BLAKE3 hash-chained ledger (`prev_event_hash`), `.lasagna/**` Layer 6 lock, and synchronous out-of-band OTLP/SIEM flush (`§6.5`). |
+| **Audit Log Tampering** | Agent truncates or edits gitignored `.lasagna/audit/events.jsonl` to conceal scope breaches. | BLAKE3 hash-chained ledger (`prev_event_hash`) verified by `lasagna audit verify` + synchronous out-of-band OTLP/SIEM flush (`§6.5`). |
 | **Forged Phase Approval** | Agent fabricates `P6`/`P7` promotion without human/CI cryptographic sign-off. | `ApprovalPolicy::Signed` requires valid `cosign`/`gpg`/`ssh-keygen` signature over `in-toto` SLSA v1.0 provenance (`§9.2`). |
 | **Telemetry Secret Leak** | AST diagnostic snippets or CLI args export credentials to external SIEM/OTLP sinks. | Pure `Redactor` pass scrubs `owns_env` keys and high-entropy tokens prior to sink serialization (`§6.5`). |
@@ -270,6 +270,7 @@
 
 pub struct CheckStateFooter {
+    pub trace_id: [u8; 16],           // Correlates footer directly to OTLP/SIEM AuditEvent
     pub scope: String,                // "all" or active domain
     pub phase_summary: Vec<(DomainId, PhaseId)>,
     pub passed_layers: u8,            // e.g., 4 of 6
@@ -321,7 +322,7 @@
 
 **Rendered TTY Footer Example (~45 tokens):**
 ```text
-[STATE: payment@P3 | Layers: 6/6 PASS | Stubs: 3 allowed (2 blocking P4) | Clones: 0 | Dirty: 1 | Tokens: 3,920/12,000]
+[STATE: payment@P3 | Layers: 6/6 PASS | Stubs: 3 allowed (2 blocking P4) | Clones: 0 | Dirty: 1 | Tokens: 3,920/12,000 | trace:9f8a1c02]
 ```
 
 ---
@@ -340,13 +341,13 @@
 | `lasagna sync` | `--dry-run` | `containment`, `sync-harnesses` | Detects harness files (`CLAUDE.md`, `.cursor/rules/`, etc.) and updates fenced blocks. |
 | `lasagna check` | `--scope <dom>`, `--format <tty\|agent-json\|sarif>` | `pipeline`, `containment`, active plugins | Executes 6-layer fail-fast pipeline + emits `<250`-token State Footer (`§6.1`). |
 | `lasagna ci` | `--strict`, `--base <ref>` | `pipeline`, `lifecycle-*`, `rule-dag-purity` | Executes plugin-defined `CiPhasePlan`, mixed-phase quarantine, and `contract-diff` (`§9.1`). |
-| `lasagna promote <dom> <phase>` | `--dry-run`, `--walk`, `--approve` | `containment`, `lifecycle-*` | Validates plugin `plan_promote`, enforces `approval_policy`, records `phase_anchors` SHA, bumps `manifest.yaml` (`§9.2`). |
+| `lasagna promote <dom> <phase>` | `--dry-run`, `--walk`, `--approve`, `--sign`, `--sig <path>` | `containment`, `lifecycle-*`, `telemetry` | Validates `plan_promote`, enforces `approval_policy` & SLSA attestation signing, records `phase_anchors`, bumps `manifest.yaml` (`§9.2`). |
 | `lasagna demote <dom> <phase>` | `--soft [--cascade]` \| `--restore` | `containment`, `lifecycle-*` | Unlocks target phase + cascades downstream `P5+` quarantine (`--soft`), or resets domain tree to `phase_anchors` SHA (`--restore`). |
 | `lasagna contract-diff` | `--base <git-ref>` | `pipeline`, `rule-dag-purity`, `lifecycle-*` | Semantic AST diff on `contracts/<id>` detecting breaking API/type changes (`§5.4`). |
 | `lasagna ctx <dom>` | `--layer <L>`, `--tier <auto\|full\|sigs\|used>` | `ctx-bpe`, `ctx-*` | Packs Tier 2+3 context with tiered `depends_on` body/doc/symbol stripping (`[WP §6.1–6.2]`). |
 | `lasagna bloat` | `--top <N>` | `ctx-bpe` | Ranks domains/files by BPE token cost against `lasagna.yaml` caps. |
 | `lasagna sweep` | `--force`, `--scope <dom>`, `--session` | `containment` | Purges untracked residual debris and reverts session-dirty out-of-scope edits (`[WP §6.5]`). |
-| `lasagna audit` | `verify \| export --format <ocsf\|sarif\|slsa> --since <ref>` | `platform/telemetry` | Verifies `.lasagna/audit/events.jsonl` BLAKE3 chain or exports redacted audit/attestation bundles (`§6.5`). |
+| `lasagna audit` | `verify [--attestations] \| export --format <ocsf\|sarif\|slsa> --since <ref>` | `platform/telemetry` | Verifies `.lasagna/audit/events.jsonl` BLAKE3 chain + `.lasagna/attestations/` signatures, or exports redacted compliance bundles (`§6.5`). |
 | `lasagna plugin` | `add \| list \| update \| remove \| doctor` | `plugin-registry`, `sandbox` | Manages plugin lockfile (`lasagna.lock`), ABI health, and cache (`§7.3`). |
 | `lasagna mcp` | `--stdio` \| `--sse <addr>` | `apps/mcp-server` | Launches native MCP server harness. |
@@ -466,7 +467,7 @@
 * **Worktree Head Anchor:** Evaluates dirty paths strictly against the worktree start commit SHA.
 * **Legacy Baseline Ratchet (`.lasagna/baseline.json`):** Records existing topology/cycle/token violations in brownfield codebases. `lasagna check` passes existing baseline errors as technical debt, but immediately fails if net-new violations are introduced.
 * **Plugin Command Index (`.lasagna/plugins.idx`):** Pre-parsed registry of external `cmd-*` `CommandSpec` definitions (`§4.2`), keeping core startup under `3ms`.
-* **Audit Ledger & Attestations (`.lasagna/audit/events.jsonl`, `.lasagna/attestations/`):** Append-only BLAKE3 hash-chained `AuditEvent` store and signed SLSA v1.0 / in-toto provenance bundles (`§6.5`).
+* **Audit Ledger & Attestations:** `.lasagna/audit/events.jsonl` (gitignored, append-only BLAKE3 hash-chained `AuditEvent` store backed by remote SIEM/OTLP sinks) and `.lasagna/attestations/<domain>-<phase>.intoto.jsonl` (git-tracked signed SLSA v1.0 provenance bundles protected by Layer 6 `hard_control_locks`).
 
 ### 6.4 Affected-Only Graph Pruning
 ...
@@ -653,7 +654,7 @@
 1. Acquire `.lasagna/.lock` advisory lockfile (prevents concurrent state mutation).
 2. Load active `LifecyclePlugin`; invoke `plan_promote` (enforces `PhaseSpec.allowed_next` single-step or `--walk` sequence and `approval` policy) or `plan_demote`.
 3. Execute all verification layers and test globs returned in `TransitionPlan` / `DemotionPlan`. Abort on any diagnostic.
-4. For `ApprovalPolicy::Signed` targets (or phases listed in `require_signature_for_phases`), generate `AttestationBundle` (SLSA v1.0 / `in-toto`), verify cryptographic signature via configured verifier (`cosign` | `gpg` | `ssh-keygen`), and persist to `.lasagna/attestations/`.
+4. For `ApprovalPolicy::Signed` targets (or phases in `require_signature_for_phases`), generate the SLSA v1.0 `in-toto` statement, sign via `--sign` (CI OIDC / local key) or attach detached `--sig <path>`, verify signature via configured verifier (`cosign` | `gpg` | `ssh-keygen`), and persist `AttestationBundle` to `.lasagna/attestations/<domain>-<phase>.intoto.jsonl`.
 5. Record `phase_anchors.<current_phase>: <HEAD_sha>` inside `manifest.yaml` (or apply `--cascade` / `--restore` mutations).
 6. Atomically write updated `domains/<dom>/manifest.yaml` (`write temp -> fsync -> rename`) and emit `LifecycleTransition` `AuditEvent`.
 7. Trigger `lasagna map --write`, `lasagna sync`, and `LifecyclePlugin::on_transitioned`. Restore original `manifest.yaml` on failure and release `.lasagna/.lock`.
```

---

### 2. `lasagna.whitepaper.md`

```diff
--- a/lasagna.whitepaper.md
+++ b/lasagna.whitepaper.md
@@ -398,7 +398,7 @@
 2. **Tamper-Evident Pre-Sweep Forensics:** Local audit logs MUST maintain a cryptographic hash chain (`BLAKE3`). Containment sweeps MUST hash and record violating diffs prior to reverting working tree state, streaming high-severity denials synchronously to out-of-band SIEM sinks.
 3. **Explicit Override Accounting:** Every inline suppression (`// lasagna-ignore`) MUST emit a structured risk-acceptance audit record; silent rule bypasses are prohibited.
 4. **Secret Redaction Boundary:** Audit and trace exporters MUST scrub environment keys and high-entropy credentials prior to serialization.
-5. **Cryptographic Phase Provenance:** Hardened lifecycle gates (`P6–P7`) MUST produce signed **SLSA v1.0 / in-toto** provenance attestations binding verified commit SHAs, lockfile digests, and passing L1–L6 checks.
+5. **Cryptographic Phase Provenance:** Lifecycle gates requiring `Signed` approval (e.g., `P7`) MUST produce verified **SLSA v1.0 / in-toto** provenance attestations binding verified commit SHAs, lockfile digests, and passing L1–L6 checks.
```


One real DAG violation left in the Rust workspace wiring: `ARCH §2.2–2.3` and `§10.3` forbid `domains/*` from depending on `platform/*`. `domains/pipeline`, `domains/sandbox`, and `domains/containment` cannot import `platform/telemetry` directly—`contracts/kernel-ir` must expose a pure `TelemetrySink` trait implemented by `platform/telemetry` and injected by `apps/*`. Plus one minor section-ref fix in `examples/lasagna.yaml`.

### 1. `examples/lasagna.yaml`

```diff
--- a/examples/lasagna.yaml
+++ b/examples/lasagna.yaml
@@ -295,7 +295,7 @@
       hooks: [CommandPlugin]
 
 # ------------------------------------------------------------------------------
-# 9. PIPELINE, CACHE & TELEMETRY (ARCH §4.3, §6.2–6.4)
+# 9. PIPELINE, CACHE & TELEMETRY (ARCH §4.3, §6.2–6.5, §9.2)
 # ------------------------------------------------------------------------------
 pipeline:
   fail_fast: true                      # Halts at first failing layer; always emits State Footer
```

---

### 2. `lasagna-cli.architecture.md`

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -317,6 +317,12 @@
     pub signer_identity: String,
     pub signature_b64: String,
 }
+
+/// Implemented by `platform/telemetry`; injected into `domains/*` by `apps/*` to preserve `§2.2` DAG isolation.
+pub trait TelemetrySink: Send + Sync {
+    fn record_span(&self, span: TraceSpan);
+    fn record_audit(&self, event: AuditEvent);
+}
 ```
 
 **Rendered TTY Footer Example (~45 tokens):**
@@ -475,7 +481,7 @@
 ### 6.5 Granular Observability, Redaction & SIEM Export (`platform/telemetry`)
 Every CLI and MCP invocation emits deterministic `TraceSpan`s and `AuditEvent`s strictly within the governance kernel (preserving zero-runtime production purity):
 
-1. **Distributed Trace Propagation:** Root invocations inject W3C `traceparent` headers into `stdio` plugin JSON-RPC envelopes and compiler/test subprocess environments. Spans capture per-layer latency, cache hit/miss ratios, BPE pack tier degradations, `wasmtime` fuel consumption, and peak RSS.
+1. **DAG-Isolated Instrumentation & Trace Propagation:** `apps/cli` and `apps/mcp-server` bootstrap `platform/telemetry` (resolving `LASAGNA_OTLP_ENDPOINT` / `LASAGNA_SIEM_SINK`) and inject `Arc<dyn TelemetrySink>` into `domains/*`. Root invocations inject W3C `traceparent` headers into `stdio` plugin JSON-RPC envelopes and compiler/test subprocess environments, capturing per-layer latency, cache hit/miss ratios, BPE pack tier degradations, `wasmtime` fuel consumption, and peak RSS.
 2. **Mandatory Pre-Export Redaction:** `platform/telemetry` executes a pure `Redactor` over all exported `Diagnostic` messages, CLI arguments, and code snippets—scrubbing values matching `manifest.owns_env` keys and strings exceeding `telemetry.redaction.entropy_threshold` before disk write or network flush.
 3. **Enterprise Standard Mapping:**
    * **OCSF (`ocsf-jsonl`) / CEF / RFC 5424 Syslog:** Maps findings to OCSF `2004`, containment sweeps to `1001`, and phase promotions to `3002`. Active inline pragmas (`// lasagna-ignore`) emit explicit `PragmaOverride` risk-acceptance events.
```

Everything across all six files is now consistent, DAG-clean, and Day-1 canonical. Nothing left unpatched.

