```diff
--- a/lasagna.whitepaper.md
+++ b/lasagna.whitepaper.md
@@ -161,7 +161,7 @@
 
 ### 3.3 Control-Plane Artifacts
 To enable stateless AI execution without conversational history, control metadata MUST be co-located:
 
-* **`REPO_MAP.md` (Root):** Machine-generated summary of all domains, current phases, and public exports.
+* **`REPO_MAP.md` (Root):** Kernel-locked summary of all domains, current phases, and public exports; automatically regenerated on `lasagna check` pass locally and verified byte-identical in CI.
 * **`AGENT.md` (Domain):** Hard-capped ($\le 600$ tokens) operational constraints, domain invariants, and local verification commands. MUST NOT duplicate code signatures.
 * **`manifest.yaml` (Domain):** Machine-readable state declaration:
@@ -255,10 +255,12 @@
 ### 5.3 Progressive Stubbing Laws
 1. **Loud Sentinels Mandatory:** Stubs MUST panic or return explicit typed sentinels (`todo!()`, `unimplemented!()`, `throw new NotImplementedError()`, `Err(NotImplemented)`).
 2. **Silent Slop Banned:** Empty catch blocks, mock returns (`return true`, `return []`), and default payloads pretending completion trigger immediate failure (`NO_SILENT_SLOP`).
-3. **Phase-Bound Pragmas:** Transient loud stubs MUST declare target burn-down phase: `// stub-until: P4`. Compiling past target phase triggers immediate build failure.
+3. **Phase-Bound Pragmas & Expiration:** Transient loud stubs MUST declare `// stub-until: P<n>`, and inline suppressions MUST declare `// lasagna-ignore: <rule> (reason: <text>, until: P<n>)`. Compiling past target phase or reaching `P7` with any active pragma fails verification (`ZeroPragmas`).
 
 ### 5.4 Demotion & Containment
 Demoting a domain to $P_k$ enforces immediate spatial containment:
 * Artifacts belonging to phases $> P_k$ are marked `QuarantinedFuture`.
 * Quarantined files are excluded from `lasagna ctx` serialization and test runs.
+* Every demotion MUST declare an explicit `--reason`, enforce `max(current_phase.approval, target_phase.approval)`, capture pre-restore BLAKE3 diff hashes before destructive checkout, and emit a tamper-chained `AuditEvent` (plus `Signed` revocation attestation when leaving `Signed` phases).
 * Re-promotion requires running the full progressive verification chain from $P_k$ upward.
@@ -418,16 +420,17 @@
 ### 8.4 Bridge to Implementation (`lasagna-cli.architecture.md`)
 To translate this whitepaper into tooling without recreating config bloat or slow plugin ecosystems, `lasagna-cli` MUST adhere to three implementation contracts:
 1. **Plugin-First Microkernel:** Workspace snapshotting, CST parsing/caching, capability sandboxing, L1–L6 orchestration, git containment, and redacted governance observability/attestation execute in the microkernel. Languages (`lang-*`), lifecycle state machines (`lifecycle-*`), architectural rules (`rule-*`), context packers (`ctx-*`), harness syncers (`sync-*`), and scaffolders (`cmd-*`) bind exclusively through the plugin ABI (with built-in defaults statically linked and third-party extensions executed via **WASM** or **Batch JSON-RPC over stdio**), compiled into cached schemas for sub-10ms hot-path enforcement.
-2. **3-Tier Config Cascade:** Zero-config opinionated defaults out of the box → Global/Profile overrides (`lasagna.yaml`) → Domain overrides (`manifest.yaml`) → Mandatory `reason:` inline pragmas.
+2. **3-Tier Config Cascade & Presets:** Named topology/lifecycle presets (`sdd-8`, `lean-4`, `lib-3`, or custom packs) keep `lasagna.yaml` compact → Global overrides (`lasagna.yaml`) → Domain overrides (`manifest.yaml`) → Expiring `reason:`/`until:` inline pragmas.
 3. **Single Source of CI Truth:** Local agent loops (`lasagna check`) and remote CI (`lasagna ci --strict`) MUST execute the exact same verification binary.
 
 ### 8.5 Governance Observability, Auditability & Cryptographic Attestation
 Zero-runtime governance requires full auditability of the enforcement kernel without injecting telemetry dependencies into production target binaries:
 
 1. **Standardized Ingestion Parity:** Governance executions MUST export traces via **OpenTelemetry (OTLP)**, security/containment events via **OCSF** (or RFC 5424 Syslog), and static findings via **SARIF 2.1.0** mapped to compliance taxonomies (`CWE`, `SOC2`, `ISO27001`).
-2. **Tamper-Evident Pre-Sweep Forensics:** Local audit logs MUST maintain a cryptographic hash chain (`BLAKE3`). Containment sweeps MUST hash and record violating diffs prior to reverting working tree state, streaming high-severity denials synchronously to out-of-band SIEM sinks.
-3. **Explicit Override Accounting:** Every inline suppression (`// lasagna-ignore`) MUST emit a structured risk-acceptance audit record; silent rule bypasses are prohibited.
-4. **Secret Redaction Boundary:** Audit and trace exporters MUST scrub environment keys and high-entropy credentials prior to serialization.
-5. **Cryptographic Phase Provenance:** Lifecycle gates requiring `Signed` approval (e.g., `P7`) MUST produce verified **SLSA v1.0 / in-toto** provenance attestations binding verified commit SHAs, lockfile digests, and passing L1–L6 checks.
+2. **Tamper-Anchored Forensics:** Local audit logs MUST maintain a `BLAKE3` hash chain anchored by a signed/external rolling tip checkpoint and rotation bridge hashes. Containment sweeps and `--restore` demotions MUST hash violating/discarded diffs prior to reverting working tree state, flushing high-severity denials and privileged state mutations synchronously to out-of-band SIEM sinks.
+3. **Complete Control-Plane & Actor Accounting:** Lifecycle transitions (promote and demote), supply-chain lockfile changes (`lasagna.lock`), `--allow-contract-change` overrides, `--force` bypasses, baseline debt mutations, and `// lasagna-ignore` pragmas MUST emit structured `AuditEvent`s bound to verified OS/OIDC/key-fingerprint actor provenance.
+4. **Secret Redaction Boundary:** Audit and trace exporters MUST scrub all workspace `owns_env` keys, deterministic credential patterns, and high-entropy tokens prior to disk write or network serialization.
+5. **Cryptographic Phase Provenance:** Lifecycle gates requiring `Signed` approval (entering or demoting out of `P7`) MUST produce verified **SLSA v1.0 / in-toto** provenance attestations binding verified commit SHAs, lockfile digests, and passing L1–L6 checks.
@@ -453,4 +456,4 @@
 ### 9.3 Failure Modes & Anti-Patterns
 1. **Folder Theater:** Creating five empty or single-function subdirectories inside a trivial 100-LOC domain solely for visual uniformity.
 2. **Config Hell (The ESLint Trap):** Letting `lasagna.yaml` balloon into hundreds of lines of micro-overrides, forcing agents to burn context deciphering project configuration.
-3. **Control-Plane Rot:** Hand-editing `REPO_MAP.md` or letting `manifest.yaml` `depends_on` drift from real AST imports. Control-plane metadata MUST be auto-generated or strictly verified against source ASTs.
+3. **Control-Plane Rot:** Hand-editing `REPO_MAP.md` or letting `manifest.yaml` `depends_on` drift from real AST imports. `REPO_MAP.md` is kernel-generated during `check` locally and verified byte-identical in CI.
 4. **Shared-Package Gravity:** Allowing `packages/` to accumulate domain business rules until it degenerates into a hidden monolith coupling all domains together.
```

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -34,11 +34,13 @@
 |---|---|---|---|
 | **Path Traversal & Symlinks** | Agent attempts path escape or symlink mutation outside domain scope. | Layer 6 evaluates canonical paths of all dirty git objects against repo root and active `--scope` before passing. |
-| **Control-Plane Tampering** | Agent edits `lasagna.yaml`, flips `phase: P4` in `manifest.yaml`, or disables `.git/hooks`. | Layer 6 fails immediately if `lasagna.yaml`, `.lasagna/`, `.git/`, or `manifest.yaml` are modified outside explicit `promote`/`demote` commands. |
+| **Control-Plane & Baseline Tampering** | Agent edits `lasagna.yaml`, `REPO_MAP.md`, `.lasagna/baseline.json`, flips `phase: P4` in `manifest.yaml`, or disables `.git/hooks`. | Layer 6 fails immediately if locked control files are modified outside dedicated kernel transactions (`check`, `promote`, `demote`, `baseline`, `plugin`). |
 | **Self-Certification Bypass** | Agent invokes `lasagna promote` after writing dummy passes. | `approval_policy` blocks `CiOrHuman` transitions locally. Layer 6 rejects unauthorized phase ceiling promotions. |
+| **Unchecked Demotion / Wipe** | Agent demotes a `P5+` domain locally or runs `demote --restore` to wipe code/locks without trace. | `demote` enforces `max(current.approval, target.approval)`, requires `--reason`, snapshots `pre_restore_diff_hash`, and emits signed attestation on `Signed` phases. |
 | **Locked Contract Bypass** | Agent modifies `contracts/B/*` while assigned to `payment`, or alters frozen contract at `P2+`. | `--scope` diff lock + `contract-diff` AST comparator rejects unauthorized contract edits without `--allow-contract-change` (audited as `ContractOverride`). |
 | **Shell Redirection Escape** | Agent writes rogue files using raw `bash` (`cat <<EOF`, `sed`, `tee`). | Post-task `lasagna check --scope <domain>` inspects `git status --porcelain`; `sweep` auto-reverts out-of-scope and locked-layer mutations (`[WP §6.5]`). |
 | **Hostile / Buggy Plugin** | Third-party `rule-*` plugin reads `.env` secrets, mutates files, or enters an infinite loop. | Default-deny capability sandbox + WASM fuel limits / subprocess `SIGKILL` timeouts (`§7.4–7.5`). |
 | **Namespace Hijacking** | Domain modifies foreign DB table, cache prefix, or route without declared ownership. | Mechanical verification of `owns_*` in `manifest.yaml` against parsed AST literals (`§5.3`). |
 | **Silent Slop Insertion** | Agent inserts empty catch blocks or dummy returns (`return true`) to pass stub checks. | `AstRuleKind::NoSilentSlop` AST inspection immediately exits with code `4` (`§5.4`). |
-| **Audit Log Tampering** | Agent truncates or edits gitignored `.lasagna/audit/events.jsonl` to conceal scope breaches. | BLAKE3 hash-chained ledger (`prev_event_hash`) verified by `lasagna audit verify` + synchronous out-of-band OTLP/SIEM flush (`§6.5`). |
+| **Audit Log Tampering & Actor Spoofing** | Agent deletes/truncates gitignored `.lasagna/audit/events.jsonl` or spoofs `GIT_AUTHOR_EMAIL`/MCP `clientInfo`. | BLAKE3 chain anchored by `.lasagna/audit/head.sig` + rotation bridge hashes + synchronous category-driven SIEM flush; `ActorIdentity` binds OS `uid`/`ppid`, CI OIDC, or key fingerprint (`§3.4`, `§6.5`). |
 | **Forged Phase Approval** | Agent fabricates `P6`/`P7` promotion without human/CI cryptographic sign-off. | `ApprovalPolicy::Signed` requires valid `cosign`/`gpg`/`ssh-keygen` signature over `in-toto` SLSA v1.0 provenance (`§9.2`). |
-| **Telemetry Secret Leak** | AST diagnostic snippets or CLI args export credentials to external SIEM/OTLP sinks. | Pure `Redactor` pass scrubs `owns_env` keys and high-entropy tokens prior to sink serialization (`§6.5`). |
+| **Telemetry Secret Leak** | AST diagnostic snippets or CLI args export credentials to external SIEM/OTLP sinks. | Pure `Redactor` pass scrubs all workspace `owns_env` keys, credential regexes, and high-entropy tokens prior to disk write or sink serialization (`§6.5`). |
@@ -267,6 +269,20 @@
     pub task_tokens: (u32, u32),      // (current, budget_cap)
 }
 
+pub enum ActorAuthStrength { VerifiedOidc, SignedKey, LocalOsCred, UnverifiedClaim }
+
+pub struct ActorIdentity {
+    pub kind: ActorKind,              // Human | Agent | Ci
+    pub id: String,
+    pub session_id: Option<String>,
+    pub host: String,
+    pub os_uid: Option<u32>,
+    pub ppid_comm: Option<String>,
+    pub key_fingerprint: Option<String>,
+    pub oidc_subject: Option<String>,
+    pub auth_strength: ActorAuthStrength,
+}
+
 pub struct AuditEvent {
     pub event_id: [u8; 16],           // UUIDv7
     pub timestamp_utc_ns: u64,
     pub trace_id: [u8; 16],           // W3C TraceContext
     pub span_id: [u8; 8],
-    pub actor: ActorIdentity,         // { kind: Human | Agent | Ci, id, session_id, host }
+    pub actor: ActorIdentity,
     pub repo_state: RepoContext,      // { repo_id, branch, head_sha, worktree, lock_hash }
-    pub category: AuditCategory,      // PipelineCheck | ContainmentViolation | LifecycleTransition | PluginSandbox | PragmaOverride
+    pub category: AuditCategory,      // PipelineCheck | ContainmentViolation | LifecycleTransition(TransitionKind) | SupplyChainChange | ContractOverride | ToolingMutation | PluginSandbox | PragmaOverride
     pub ocsf_class_uid: u32,          // 2004 (Detection Finding) | 1001 (File Activity) | 3002 (Authentication/Approval)
     pub outcome: AuditOutcome,        // Allow | Deny | Revert | Fault
     pub exit_code: u8,
+    pub forced: bool,                 // True when --force bypasses a safety precondition
+    pub reason: Option<String>,       // Mandatory on demote, --force, and pragma overrides
     pub target_domain: Option<DomainId>,
+    pub transition: Option<TransitionAuditDetail>, // { from_phase, to_phase, cascaded_domains, quarantined_paths, restored_from_sha, pre_restore_diff_hash }
     pub artifacts: Vec<ArtifactRef>,  // { path, pre_blake3, post_blake3 }
     pub control_mappings: Vec<String>,// e.g. ["SOC2:CC8.1", "ISO27001:A.8.9", "CWE-798"]
     pub prev_event_hash: [u8; 32],    // BLAKE3 chain link
     pub event_hash: [u8; 32],         // blake3(canonical_json(self without event_hash))
 }
+
+pub enum TransitionKind { Promote, DemoteSoft, DemoteRestore }
@@ -323,19 +339,20 @@
 
 | Command | Primary Flags | Orchestrated Domains | Action |
 |---|---|---|---|
-| `lasagna init` | `--preset <name>`, `--lang <id>` | `cmd-scaffolder` | Generates root topology, `lasagna.yaml`, `AGENT.md`, starter blueprints. |
+| `lasagna init` | `--preset <name>`, `--lifecycle <preset>`, `--lang <id>` | `cmd-scaffolder` | Generates root topology, compact `lasagna.yaml`, `AGENTS.md`, starter blueprints. |
+| `lasagna preset` | `create <name> --from <dir> \| list \| validate` | `cmd-scaffolder`, `lifecycle-*` | Authors, validates, and lists portable topology + lifecycle preset bundles. |
 | `lasagna add domain <id>` | `--layout <flat\|dir>`, `--lang <id>` | `cmd-scaffolder`, `rule-topology` | Scaffolds domain tree under requested topology mode with initial `P0` manifest. |
 | `lasagna add contract <id>` | `--idl <proto\|openapi\|native>` | `cmd-scaffolder` | Scaffolds dedicated `contracts/<id>` crate/package. |
 | `lasagna codegen <id>` | `--strict` | `plugin-registry`, `sandbox`, `codegen-*` | Compiles IDL in `contracts/<id>/idl/` to `contracts/<id>/gen/` via `codegen-*` plugin (`ToolingMutation` audited). |
-| `lasagna map` | `--write` | `cmd-scaffolder`, `rule-dag-purity` | Regenerates `REPO_MAP.md` directly from AST + manifest truth (`[WP §9.3]`). |
-| `lasagna sync` | `--dry-run` | `containment`, `sync-harnesses` | Detects harness files (`CLAUDE.md`, `.cursor/rules/`, etc.) and updates fenced blocks. |
-| `lasagna check` | `--scope <dom>`, `--format <tty\|agent-json\|sarif>` | `pipeline`, `containment`, active plugins | Executes 6-layer fail-fast pipeline + emits `<250`-token State Footer (`§6.1`). |
-| `lasagna ci` | `--strict`, `--base <ref>` | `pipeline`, `lifecycle-*`, `rule-dag-purity` | Executes plugin-defined `CiPhasePlan`, mixed-phase quarantine, and `contract-diff` (`§9.1`). |
+| `lasagna sync` | `--dry-run` | `containment`, `sync-harnesses` | Detects harness files (`CLAUDE.md`, `.cursor/rules/`, etc.) and updates fenced blocks (`ToolingMutation` audited). |
+| `lasagna check` | `--scope <dom>`, `--format <tty\|agent-json\|sarif>` | `pipeline`, `containment`, active plugins | Executes 6-layer fail-fast pipeline, atomically updates `REPO_MAP.md` on local pass (asserts parity in `--strict`), and emits `<250`-token State Footer (`§6.1`). |
+| `lasagna ci` | `--strict`, `--base <ref>` | `pipeline`, `lifecycle-*`, `rule-dag-purity` | Executes plugin-defined `CiPhasePlan`, asserts `REPO_MAP.md` parity, checks mixed-phase quarantine, and runs `contract-diff` (`§9.1`). |
 | `lasagna promote <dom> <phase>` | `--dry-run`, `--walk`, `--approve`, `--sign`, `--sig <path>` | `containment`, `lifecycle-*`, `telemetry` | Validates `plan_promote`, enforces `approval_policy` & SLSA attestation signing, records `phase_anchors`, bumps `manifest.yaml`, refreshes `REPO_MAP.md` (`§9.2`). |
-| `lasagna demote <dom> <phase>` | `--soft [--cascade]` \| `--restore` | `containment`, `lifecycle-*` | Unlocks target phase + cascades downstream `P5+` quarantine (`--soft`), or resets domain tree to `phase_anchors` SHA (`--restore`). |
+| `lasagna demote <dom> <phase>` | `--reason <text>`, `--soft [--cascade]` \| `--restore [--force]`, `--sign`, `--sig <path>` | `containment`, `lifecycle-*`, `telemetry` | Enforces `max(current, target)` approval, captures `pre_restore_diff_hash`, quarantines/restores domain, refreshes `REPO_MAP.md`, and emits audited `LifecycleTransition` (`§9.2`). |
 | `lasagna contract-diff` | `--base <git-ref>` | `pipeline`, `rule-dag-purity`, `lifecycle-*` | Semantic AST diff on `contracts/<id>` detecting breaking API/type changes (`§5.4`). |
 | `lasagna ctx <dom>` | `--layer <L>`, `--tier <auto\|full\|sigs\|used>` | `ctx-bpe`, `ctx-*` | Packs Tier 2+3 context with tiered `depends_on` body/doc/symbol stripping (`[WP §6.1–6.2]`). |
 | `lasagna bloat` | `--top <N>` | `ctx-bpe` | Ranks domains/files by BPE token cost against `lasagna.yaml` caps. |
-| `lasagna sweep` | `--force`, `--scope <dom>`, `--session` | `containment` | Purges untracked residual debris and reverts session-dirty out-of-scope edits (`[WP §6.5]`). |
-| `lasagna audit` | `verify [--attestations] \| export --format <ocsf\|sarif\|slsa> --since <ref>` | `platform/telemetry` | Verifies `.lasagna/audit/events.jsonl` BLAKE3 chain + `.lasagna/attestations/` signatures, or exports redacted compliance bundles (`§6.5`). |
-| `lasagna plugin` | `add \| list \| update \| remove \| doctor` | `plugin-registry`, `sandbox` | Manages plugin lockfile (`lasagna.lock`), ABI health, and cache (`§7.3`). |
+| `lasagna sweep` | `--force --reason <text>`, `--scope <dom>`, `--session` | `containment` | Purges untracked residual debris and reverts session-dirty out-of-scope edits (`[WP §6.5]`). |
+| `lasagna baseline` | `init \| prune --reason <text>` | `pipeline`, `telemetry` | Initializes or trims `.lasagna/baseline.json` legacy tech-debt ratchet under `ToolingMutation` audit. |
+| `lasagna audit` | `verify [--attestations] \| export --format <ocsf\|sarif\|slsa> --since <ref>` | `platform/telemetry` | Verifies `.lasagna/audit/events.jsonl` BLAKE3 chain + `.lasagna/audit/head.sig` + rotation bridges + `.lasagna/attestations/`, or exports redacted bundles (`§6.5`). |
+| `lasagna plugin` | `add \| list \| update \| remove \| doctor` | `plugin-registry`, `sandbox`, `telemetry` | Manages plugin lockfile (`lasagna.lock`), ABI health, and cache; emits `SupplyChainChange` audit events (`§7.3`). |
 | `lasagna mcp` | `--stdio` \| `--sse <addr>` | `apps/mcp-server` | Launches native MCP server harness. |
@@ -355,7 +372,7 @@
 ### 4.3 Native MCP Server (`apps/mcp-server`)
 Exposes all registered CLI commands dynamically through JSON-RPC tool definitions:
-* **Identity & Trace Binding:** Extracts `clientInfo.name`, `session_id`, and W3C `_meta.traceparent` from MCP initialization/requests into `ActorIdentity` (`kind: Agent`) and `TraceSpan` context.
+* **Identity & Trace Binding:** Extracts `clientInfo.name` and `session_id` (tagged `auth_strength: UnverifiedClaim`) alongside OS `uid`/`ppid` and W3C `_meta.traceparent` into `ActorIdentity` (`kind: Agent`) and `TraceSpan` context.
 * `lasagna_ctx`: Returns context slice with target write locks and token counts.
 * `lasagna_check`: Returns structured diagnostics and State Footer.
 * `lasagna_promote`: Executes gate check and updates manifest.
@@ -378,7 +395,7 @@
 ### 5.2 3-Tier Config & Pragma Resolver (`plugins/rule-topology/core`)
 Config precedence resolves deterministically from lowest to highest specificity:
-$$\text{Built-in Defaults} \prec \text{Root } \texttt{lasagna.yaml} \prec \text{Domain } \texttt{manifest.yaml} \prec \text{Inline Pragma}$$
-* **Mandatory Pragma Reason:** Inline suppressions (`// lasagna-ignore: <rule_id> (reason: <text>)`) missing a non-empty `reason:` string are rejected as `INVALID_PRAGMA` and do not suppress diagnostics.
+$$\text{Preset Defaults} \prec \text{Root } \texttt{lasagna.yaml} \prec \text{Domain } \texttt{manifest.yaml} \prec \text{Inline Pragma}$$
+* **Mandatory Pragma Reason & Expiry:** Inline suppressions (`// lasagna-ignore: <rule_id> (reason: <text>, until: P<n>)`) missing a non-empty `reason:` or expired/invalid `until:` target are rejected as `INVALID_PRAGMA` and do not suppress diagnostics.
@@ -435,7 +452,8 @@
 ### 6.1 The 6-Layer Fail-Fast Pipeline (`apps/cli`)
 Implements `[WP §8.3]`. Execution short-circuits immediately after the first stage producing `Severity::Error` (bypassed only via `--no-fail-fast`). **Regardless of early exit, `apps/cli` MUST emit the `CheckStateFooter` (`§3.4`) and flush `TraceSpan`/`AuditEvent` telemetry (`§6.5`) before terminating.**
+On a passing run (`Exit 0`), local `lasagna check` atomically refreshes `REPO_MAP.md` if the snapshot hash changed (kernel-exempt from `--scope` containment); `lasagna ci` / `--strict` asserts `REPO_MAP.md` byte-parity and fails (`Exit 1`) on drift without writing to disk.
@@ -466,7 +484,8 @@
 * **Worktree Head Anchor:** Evaluates dirty paths strictly against the worktree start commit SHA.
 * **Legacy Baseline Ratchet (`.lasagna/baseline.json`):** Records existing topology/cycle/token violations in brownfield codebases. `lasagna check` passes existing baseline errors as technical debt, but immediately fails if net-new violations are introduced.
 * **Plugin Command Index (`.lasagna/plugins.idx`):** Pre-parsed registry of external `cmd-*` `CommandSpec` definitions (`§4.2`), keeping core startup under `3ms`.
-* **Audit Ledger & Attestations:** `.lasagna/audit/events.jsonl` (gitignored, append-only BLAKE3 hash-chained `AuditEvent` store backed by remote SIEM/OTLP sinks) and `.lasagna/attestations/<domain>-<phase>.intoto.jsonl` (git-tracked signed SLSA v1.0 provenance bundles protected by Layer 6 `hard_control_locks`).
+* **Map Fingerprint Cache (`.lasagna/cache/repo_map.blake3`):** Avoids rewriting unchanged `REPO_MAP.md` on warm `check` passes.
+* **Audit Ledger, Anchor & Attestations:** `.lasagna/audit/events.jsonl` (append-only BLAKE3 hash-chained store with rotation bridge headers), `.lasagna/audit/head.sig` (signed/anchored rolling tip hash preventing local truncation), and `.lasagna/attestations/<domain>-<phase>.intoto.jsonl` (git-tracked signed SLSA v1.0 provenance bundles protected by Layer 6 `hard_control_locks`).
@@ -480,12 +499,12 @@
 ### 6.5 Granular Observability, Redaction & SIEM Export (`platform/telemetry`)
 Every CLI and MCP invocation emits deterministic `TraceSpan`s and `AuditEvent`s strictly within the governance kernel (preserving zero-runtime production purity):
 
-1. **DAG-Isolated Instrumentation & Trace Propagation:** `apps/cli` and `apps/mcp-server` bootstrap `platform/telemetry` (resolving `LASAGNA_OTLP_ENDPOINT` / `LASAGNA_SIEM_SINK`) and inject `Arc<dyn TelemetrySink>` into `domains/*`. Root invocations inject W3C `traceparent` headers into `stdio` plugin JSON-RPC envelopes and compiler/test subprocess environments, capturing per-layer latency, cache hit/miss ratios, BPE pack tier degradations, `wasmtime` fuel consumption, and peak RSS.
-2. **Mandatory Pre-Export Redaction:** `platform/telemetry` executes a pure `Redactor` over all exported `Diagnostic` messages, CLI arguments, and code snippets—scrubbing values matching `manifest.owns_env` keys and strings exceeding `telemetry.redaction.entropy_threshold` before disk write or network flush.
+1. **DAG-Isolated Instrumentation & Verified Actor Binding:** `apps/cli` and `apps/mcp-server` bootstrap `platform/telemetry` (resolving `LASAGNA_OTLP_ENDPOINT` / `LASAGNA_SIEM_SINK`), bind `ActorIdentity` (`LocalOsCred`, `VerifiedOidc`, `SignedKey`, or `UnverifiedClaim`), and inject `Arc<dyn TelemetrySink>` into `domains/*`. Root invocations inject W3C `traceparent` headers into `stdio` plugin JSON-RPC envelopes and compiler/test subprocess environments, capturing per-layer latency, cache hit/miss ratios, BPE pack tier degradations, `wasmtime` fuel consumption, and peak RSS.
+2. **Mandatory Pre-Export Redaction:** `platform/telemetry` executes a pure `Redactor` over all exported `Diagnostic` messages, CLI arguments, and code snippets—scrubbing values matching *all* workspace `owns_env` keys, deterministic secret patterns (DSNs, private keys, AWS/GitHub/JWT/Bearer tokens), and strings exceeding `telemetry.redaction.entropy_threshold` before disk write or network flush.
 3. **Enterprise Standard Mapping:**
    * **OCSF (`ocsf-jsonl`) / CEF / RFC 5424 Syslog:** Maps findings to OCSF `2004`, containment sweeps/restores to `1001`, and phase promotions/demotions/supply-chain approvals to `3002`. Active inline pragmas (`// lasagna-ignore`) emit explicit `PragmaOverride` risk-acceptance events.
    * **SARIF 2.1.0:** Populates `tool.driver.taxa` with `CWE`, `SOC2`, and `ISO27001` rule mappings for compliance dashboards.
-4. **SLA-Preserving Flush Policy:** Passing runs (`Exit 0`) and `Exit 1`/`5` append locally to `.lasagna/audit/events.jsonl` and flush OTLP asynchronously so `§0.2` latency SLAs (`<20ms` L1–L2) hold. High-severity exit codes listed in `telemetry.exporters.siem.emit_on_exit_codes` (`[2, 3, 4, 6, 7]`) block process exit until remote SIEM/OTLP delivery confirms, failing with Exit `7` when `fail_closed_on_sink_error: true`.
+4. **Category- & Severity-Gated Flush Policy:** Standard `Exit 0`/`1`/`5` runs append locally, update `.lasagna/audit/head.sig`, and flush OTLP asynchronously so `§0.2` latency SLAs (`<20ms` L1–L2) hold. High-severity exit codes (`emit_on_exit_codes: [2, 3, 4, 6, 7]`) **and** privileged audit categories (`emit_on_categories: [LifecycleTransition, ContainmentViolation, SupplyChainChange, PragmaOverride, ContractOverride]`, regardless of `Exit 0`) block process exit until remote SIEM/OTLP delivery confirms, failing with Exit `7` when `fail_closed_on_sink_error: true`.
@@ -540,7 +559,7 @@
     MaxFlowCyclomatic(u16), NoExternalIo, ZeroCrossDomainImports,
     EnforceNamespaceOwnership, RequireBehavioralContractPass, RequireReachabilityBfs,
-    RuleOfThreeClones, ZeroDeadExports, ZeroUnusedDeps,
+    RuleOfThreeClones, ZeroDeadExports, ZeroUnusedDeps, ZeroPragmas,
 }
 ```
@@ -603,7 +622,7 @@
 1. Inspects active worktree via `git diff --name-only` and `git status --porcelain`.
 2. Validates all modified files against active `--scope <domain>` and declared `write_rules` in `PhaseSpec`.
-3. Fails immediately if `.lasagna/`, `lasagna.yaml`, `lasagna.lock`, or `manifest.yaml` are modified outside promote/demote transactions.
+3. Fails immediately if `.lasagna/`, `lasagna.yaml`, `lasagna.lock`, `REPO_MAP.md`, or `manifest.yaml` are modified outside kernel transactions (`check`, `promote`, `demote`, `baseline`, `plugin`).
 4. Any mutation violating scope or phase ceiling triggers Layer 6 exit code `6`; `lasagna sweep` reverts violating paths.
@@ -619,14 +638,15 @@
 ### 8.3 Worktree Anchors, Demotion & Phase-Aware Sweeper
 * **Branch-Safe Phase Anchors:** `promote` records `phase_anchors.<PhaseId>: <git_HEAD_sha>` directly inside `domains/<dom>/manifest.yaml` before bumping `phase`, eliminating cross-branch global tag collisions.
 * **Demotion Mechanics:**
-  * `demote <dom> <target> --soft [--cascade]`: Sets domain phase to target and moves all artifacts in phases `> target` into `QuarantinedFuture` state. Quarantined layers are stripped from `lasagna ctx` payloads and excluded from L4/L5 checks until re-promotion.
-  * `demote <dom> <target> --restore [--force]`: Verifies clean working tree under `domains/<dom>/`, reads `phase_anchors.<target>` SHA from `manifest.yaml`, and executes `git checkout <sha> -- domains/<dom>/`.
+  * `demote <dom> <target> --reason <text> --soft [--cascade]`: Enforces `max(current_phase.approval, target_phase.approval)`, sets domain phase to target, and moves all artifacts in phases `> target` into `QuarantinedFuture` state (excluded from `lasagna ctx` and L4/L5 checks).
+  * `demote <dom> <target> --reason <text> --restore [--force]`: Enforces `max(current_phase.approval, target_phase.approval)`, verifies clean working tree under `domains/<dom>/` (unless `--force`), snapshots `pre_restore_diff_hash` + `ArtifactRef` hashes into `AuditEvent` (`ocsf_class_uid: 1001` + `3002`), reads `phase_anchors.<target>` SHA from `manifest.yaml`, and executes `git checkout <sha> -- domains/<dom>/`.
 * **Phase-Aware Sweeper (`sweep`):** Inspects working tree diffs against the base commit SHA. Captures `pre_blake3` hashes and target paths into `AuditEvent.artifacts` (`ocsf_class_uid: 1001`) before immediately reverting untracked debris, out-of-scope edits, and `write_rules` violations.
@@ -637,8 +657,9 @@
 ### 8.5 Scaffolder Template Engine (`plugins/cmd-scaffolder`)
-Embeds `minijinja` blueprints via `include_dir!` (`ts-api`, `rust-workspace`, `go-service`, `python-worker`). Generated output contains **zero references or dependencies** on `lasagna` (`[WP §8.1]`).
+Embeds `minijinja` blueprints via `include_dir!` (`ts-api`, `rust-workspace`, `go-service`, `python-worker`) plus built-in lifecycle presets (`sdd-8`, `lean-4`, `lib-3`) and supports `lasagna preset create|list|validate` for custom org topology/lifecycle packs. Generated output contains **zero references or dependencies** on `lasagna` (`[WP §8.1]`).
@@ -661,16 +682,16 @@
-| **`P7`** | `Signed` | Performance tuning; contracts & dependencies `Locked` | `RuleOfThreeClones`, `ZeroDeadExports`, `ZeroUnusedDeps`, strict caps | Upstream $\ge P5$; `apps/*` `Production` | L4 `--strict`; L5 regression bench + SLSA/in-toto attestation |
+| **`P7`** | `Signed` | Performance tuning; contracts & dependencies `Locked` | `RuleOfThreeClones`, `ZeroDeadExports`, `ZeroUnusedDeps`, `ZeroPragmas`, strict caps | Upstream $\ge P5$; `apps/*` `Production` | L4 `--strict`; L5 regression bench + SLSA/in-toto attestation |
 
 ### 9.2 Transactional `promote` / `demote` Flow
 1. Acquire `.lasagna/.lock` advisory lockfile (prevents concurrent state mutation).
 2. Load active `LifecyclePlugin`; invoke `plan_promote` (enforces `PhaseSpec.allowed_next` single-step or `--walk` sequence and `approval` policy) or `plan_demote` (requires `--reason` and enforces `max(current_phase.approval, target_phase.approval)`).
 3. Execute all verification layers and test globs returned in `TransitionPlan` / `DemotionPlan`. Abort on any diagnostic.
-4. For `ApprovalPolicy::Signed` targets (or phases in `require_signature_for_phases`), generate the SLSA v1.0 `in-toto` statement, sign via `--sign` (CI OIDC / local key) or attach detached `--sig <path>`, verify signature via configured verifier (`cosign` | `gpg` | `ssh-keygen`), and persist `AttestationBundle` to `.lasagna/attestations/<domain>-<phase>.intoto.jsonl`.
-5. Record `phase_anchors.<current_phase>: <HEAD_sha>` inside `manifest.yaml` (or apply `--cascade` / `--restore` mutations).
-6. Atomically write updated `domains/<dom>/manifest.yaml` (`write temp -> fsync -> rename`) and emit `LifecycleTransition` `AuditEvent`.
-7. Trigger `lasagna map --write`, `lasagna sync`, and `LifecyclePlugin::on_transitioned`. Restore original `manifest.yaml` on failure and release `.lasagna/.lock`.
+4. For `ApprovalPolicy::Signed` promotions or demotions out of `require_signature_for_phases`, generate the SLSA v1.0 `in-toto` transition/revocation statement, sign via `--sign` or attach detached `--sig <path>`, verify signature via configured verifier (`cosign` | `gpg` | `ssh-keygen`), and persist `AttestationBundle` to `.lasagna/attestations/<domain>-<phase>.intoto.jsonl`.
+5. For `demote --restore`, compute `pre_restore_diff_hash` and pre-checkout `ArtifactRef`s before running `git checkout`. Record `phase_anchors.<current_phase>: <HEAD_sha>` inside `manifest.yaml` (or apply `--cascade` / `--restore` mutations).
+6. Atomically write updated `domains/<dom>/manifest.yaml` (`write temp -> fsync -> rename`), emit `LifecycleTransition` (`Promote | DemoteSoft | DemoteRestore`) `AuditEvent`, and synchronously flush remote SIEM/OTLP.
+7. Regenerate `REPO_MAP.md` atomically, run `lasagna sync`, and invoke `LifecyclePlugin::on_transitioned`. Restore original `manifest.yaml` on failure and release `.lasagna/.lock`.
```

```diff
--- a/examples/lasagna.yaml
+++ b/examples/lasagna.yaml
@@ -115,152 +115,12 @@
 # ------------------------------------------------------------------------------
 # 6. LIFECYCLE SCHEMA (Compiled & cached in .lasagna/cache/lifecycle/, ARCH §7.2, §9.1)
 # ------------------------------------------------------------------------------
 lifecycle:
-  plugin: lifecycle-sdd
-  initial_phase: P0
-
-  phases:
-    - id: P0
-      rank: 0
-      name: "Discovery"
-      allowed_next: [P1]
-      approval: Agent
-      write_rules:
-        - { glob: "manifest.yaml", access: Writable }
-        - { glob: "AGENT.md", access: Writable }
-        - { glob: "**/*.{ts,tsx,rs,go,py}", access: Forbidden }
-      ast_rules:
-        - { glob: "**", rule: ZeroCrossDomainImports }
-        - { glob: "**", rule: EnforceNamespaceOwnership }
-      quarantine: { min_upstream_rank: 0, allow_fake_fallback: false }
-      ci_plan: { scope: [L1, L2], test_globs: [], app_mount_policy: Forbidden, strict: false }
-
-    - id: P1
-      rank: 1
-      name: "Contract"
-      allowed_next: [P2, P0]
-      approval: Agent
-      write_rules:
-        - { glob: "contracts/**", access: Writable }
-        - { glob: "domains/**", access: Forbidden }
-        - { glob: "apps/**", access: Forbidden }
-      ast_rules:
-        - { glob: "contracts/**", rule: NoFunctionBodies }
-        - { glob: "contracts/**", rule: NoBranchingOrDefaults }
-        - { glob: "contracts/**", rule: NoUntypedEscapeHatches }
-      quarantine: { min_upstream_rank: 1, allow_fake_fallback: false }
-      ci_plan: { scope: [L1, L2, L3, L4], test_globs: [], app_mount_policy: Forbidden, strict: false }
-
-    - id: P2
-      rank: 2
-      name: "System Skeleton"
-      allowed_next: [P3, P1]
-      approval: Agent
-      write_rules:
-        - { glob: "contracts/**", access: AdditiveContractOnly }
-        - { glob: "domains/**/ports/**", access: Writable }
-        - { glob: "domains/**/flow/**", access: Writable }
-        - { glob: "domains/**/core/**", access: Writable }
-        - { glob: "domains/**/adapters/fakes/**", access: Writable }
-        - { glob: "domains/**/adapters/**/!(*fake*)*", access: Forbidden }
-        - { glob: "apps/**/mounts/**", access: Writable }
-      ast_rules:
-        - { glob: "domains/**/flow/**", rule: StubOnlyWithSentinel }
-        - { glob: "domains/**/core/**", rule: StubOnlyWithSentinel }
-        - { glob: "domains/**/adapters/fakes/**", rule: NoExternalIo }
-        - { glob: "**", rule: NoSilentSlop }
-      quarantine: { min_upstream_rank: 1, allow_fake_fallback: true }
-      ci_plan: { scope: [L1, L2, L3, L4, L5], test_globs: ["**/*.smoke.*"], app_mount_policy: DevFlagged, strict: false }
-
-    - id: P3
-      rank: 3
-      name: "Flow Orchestration"
-      allowed_next: [P4, P2]
-      approval: Agent
-      write_rules:
-        - { glob: "contracts/**", access: Locked }
-        - { glob: "domains/**/flow/**", access: Writable }
-        - { glob: "domains/**/ports/**", access: Writable }
-        - { glob: "domains/**/core/**", access: Locked }
-        - { glob: "domains/**/adapters/**/!(*fake*)*", access: Forbidden }
-      ast_rules:
-        - { glob: "domains/**/flow/**", rule: ZeroStubs }
-        - { glob: "domains/**/flow/**", rule: { MaxFlowCyclomatic: 4 } }
-        - { glob: "domains/**/flow/**", rule: ZeroCrossDomainImports }
-        - { glob: "domains/**/core/**", rule: StubOnlyWithSentinel }
-      quarantine: { min_upstream_rank: 1, allow_fake_fallback: true }
-      ci_plan: { scope: [L1, L2, L3, L4, L5], test_globs: ["**/*.flow.*"], app_mount_policy: DevFlagged, strict: false }
-
-    - id: P4
-      rank: 4
-      name: "Pure Core"
-      allowed_next: [P5, P3]
-      approval: Agent
-      write_rules:
-        - { glob: "contracts/**", access: Locked }
-        - { glob: "domains/**/flow/**", access: Locked }
-        - { glob: "domains/**/core/**", access: Writable }
-        - { glob: "domains/**/tests/**/*.unit.*", access: Writable }
-        - { glob: "domains/**/tests/**/*.prop.*", access: Writable }
-        - { glob: "domains/**/adapters/**/!(*fake*)*", access: Forbidden }
-      ast_rules:
-        - { glob: "domains/**/core/**", rule: ZeroStubs }
-        - { glob: "domains/**/core/**", rule: PureOnly }
-        - { glob: "domains/**/core/**", rule: RequirePureValueSignatures }
-        - { glob: "domains/**/core/**", rule: NoInfraAnnotations }
-      quarantine: { min_upstream_rank: 1, allow_fake_fallback: true }
-      ci_plan: { scope: [L1, L2, L3, L4, L5], test_globs: ["**/*.unit.*", "**/*.prop.*"], app_mount_policy: DevFlagged, strict: false }
-
-    - id: P5
-      rank: 5
-      name: "Adapters"
-      allowed_next: [P6, P4]
-      approval: CiOrHuman                # Blocks autonomous local self-certification to P5+
-      write_rules:
-        - { glob: "contracts/**", access: Locked }
-        - { glob: "domains/**/flow/**", access: Locked }
-        - { glob: "domains/**/core/**", access: Locked }
-        - { glob: "domains/**/adapters/**", access: Writable }
-        - { glob: "domains/**/tests/**/*.integration.*", access: Writable }
-      ast_rules:
-        - { glob: "domains/**/adapters/**", rule: EnforceNamespaceOwnership }
-        - { glob: "domains/**/adapters/**", rule: RequireBehavioralContractPass }
-      quarantine: { min_upstream_rank: 4, allow_fake_fallback: false }
-      ci_plan: { scope: [L1, L2, L3, L4, L5], test_globs: ["contracts/*/tests/**", "**/*.integration.*"], app_mount_policy: Staging, strict: false }
-
-    - id: P6
-      rank: 6
-      name: "Live Cutover"
-      allowed_next: [P7, P5]
-      approval: CiOrHuman
-      write_rules:
-        - { glob: "contracts/**", access: Locked }
-        - { glob: "domains/**", access: Locked }
-        - { glob: "apps/**/mounts/**", access: Writable }
-        - { glob: "domains/**/tests/**/*.e2e.*", access: Writable }
-      ast_rules:
-        - { glob: "domains/**", rule: RequireReachabilityBfs }
-      quarantine: { min_upstream_rank: 5, allow_fake_fallback: false }
-      ci_plan: { scope: [L1, L2, L3, L4, L5, L6], test_globs: ["**/*.e2e.*"], app_mount_policy: Production, strict: false }
-
-    - id: P7
-      rank: 7
-      name: "Hardening"
-      allowed_next: []
-      approval: Signed
-      write_rules:
-        - { glob: "contracts/**", access: Locked }
-        - { glob: "domains/**", access: Locked }
-      ast_rules:
-        - { glob: "domains/**/core/**", rule: RuleOfThreeClones }
-        - { glob: "**", rule: ZeroDeadExports }
-        - { glob: "**", rule: ZeroUnusedDeps }
-      quarantine: { min_upstream_rank: 5, allow_fake_fallback: false }
-      ci_plan: { scope: [L1, L2, L3, L4, L5, L6], test_globs: ["**/*.bench.*"], app_mount_policy: Production, strict: true }
+  plugin: lifecycle-sdd
+  preset: sdd-8                        # sdd-8 | lean-4 | lib-3 | custom bundle
 
 # ------------------------------------------------------------------------------
 # 7. CONTAINMENT, HARNESS SYNC & SWEEP (WP §6.5, ARCH §8.1–8.3)
@@ -269,9 +129,11 @@
 containment:
   worktree_fencing: true
-  hard_control_locks:                  # Modified strictly via init/promote/demote; else Exit 6
+  hard_control_locks:                  # Modified strictly via kernel commands; else Exit 6
     - ".git/**"
     - ".lasagna/**"
     - "lasagna.yaml"
     - "lasagna.lock"
+    - "REPO_MAP.md"
     - "**/manifest.yaml"
@@ -355,14 +217,17 @@
   redaction:
     enabled: true
-    scrub_env_keys_from_manifests: true
+    scrub_all_domain_envs: true
+    scrub_secret_patterns: true        # DSNs, private keys, AWS/GitHub/JWT/Bearer tokens
     entropy_threshold: 4.5
 
   audit_ledger:
     local_path: .lasagna/audit/events.jsonl
+    checkpoint_sig: .lasagna/audit/head.sig
     hash_chain: blake3                 # prev_event_hash -> event_hash integrity chain
     max_file_mb: 50
     rotate_keep: 10
     fail_closed_on_sink_error: false   # Enforce true in CI / P6-P7 pipelines
 
   exporters:
     otlp:
       enabled: true
       endpoint: "${LASAGNA_OTLP_ENDPOINT}"
       protocol: grpc                   # grpc | http-json; propagates W3C traceparent
       sample_rate: 1.0
     siem:
       enabled: true
       format: ocsf-jsonl               # ocsf-jsonl | cef | syslog-rfc5424
       sink: "${LASAGNA_SIEM_SINK}"     # https://... | syslog+tls://...
       emit_on_exit_codes: [2, 3, 4, 6, 7]
+      emit_on_categories:
+        - LifecycleTransition
+        - ContainmentViolation
+        - SupplyChainChange
+        - PragmaOverride
+        - ContractOverride
     attestation:
       format: slsa-v1-intoto
       output_dir: .lasagna/attestations/
```

Missed four alignment spots across the AST/ABI structs, cache keys, `anti_slop` config, and test pyramid. Here are the remaining patches:

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -286,6 +286,15 @@
     pub event_hash: [u8; 32],         // blake3(canonical_json(self without event_hash))
 }
 
+pub struct TransitionAuditDetail {
+    pub from_phase: PhaseId,
+    pub to_phase: PhaseId,
+    pub cascaded_domains: Vec<DomainId>,
+    pub quarantined_paths: Vec<PathBuf>,
+    pub restored_from_sha: Option<String>,
+    pub pre_restore_diff_hash: Option<[u8; 32]>,
+}
+
 pub enum TransitionKind { Promote, DemoteSoft, DemoteRestore }
```

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -478,7 +478,7 @@
 * **IR Store (`.lasagna/cache/modules/<blake3>.bin`):** Stores serialized `ParsedModule` (`§3.2`) via `bincode`. Cache key formula:
   $$K = \texttt{blake3}(\text{file\_bytes} \parallel \text{resolved\_domain\_config\_hash} \parallel \text{lang\_profile\_hash} \parallel \text{resolver\_configs\_hash} \parallel \text{plugin\_abi\_hash})$$
   Zero stale reads: changing a rule in `lasagna.yaml` or updating a `lang-*` plugin invalidates only affected domain cache keys.
-* **Compiled Lifecycle Schema (`.lasagna/cache/lifecycle/<plugin_hash>.bin`):** Caches `LifecyclePlugin::describe()` output so L1–L3 and L6 read phase write-locks and AST rules in `<1ms` without spawning plugins.
+* **Compiled Lifecycle Schema (`.lasagna/cache/lifecycle/<preset_or_plugin_hash>.bin`):** Caches resolved preset or `LifecyclePlugin::describe()` output so L1–L3 and L6 read phase write-locks, `approval` parity, and AST rules in `<1ms` without spawning plugins.
```

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -540,7 +540,7 @@
     fn plan_promote(
         &self, dom: &DomainState, target: &PhaseId, graph: &DomainGraph, snap: &WorkspaceSnapshot,
     ) -> Result<TransitionPlan, Vec<Diagnostic>>;
     fn plan_demote(
-        &self, dom: &DomainState, target: &PhaseId, mode: DemoteMode, graph: &DomainGraph, snap: &WorkspaceSnapshot,
+        &self, dom: &DomainState, target: &PhaseId, opts: &DemoteOpts, graph: &DomainGraph, snap: &WorkspaceSnapshot,
     ) -> Result<DemotionPlan, Vec<Diagnostic>>;
     fn on_transitioned(&self, event: TransitionEvent) -> Result<(), PluginErr>;
 }
```

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -706,7 +706,7 @@
 ### 10.1 Test Pyramid
 * **Pure Unit & Property Tests (`domains/*/tests/`, `plugins/*/tests/`):** `proptest` fuzzing `rule-dag-purity` against randomized cyclic/acyclic graphs, `rule-topology` path traversal payloads, `LifecycleSchema` rule evaluation, and `plugins/lifecycle-sdd` `P0–P7` transition invariants without touching disk.
 * **Golden Snapshot Tests (`insta`):** Byte-exact snapshot assertions for `--format agent-json`, `CheckStateFooter` (`§3.4`), OCSF/SARIF 2.1.0 outputs, `Redactor` secret scrubbing, `ctx` stripped outputs, and fenced `sync` mutations.
-* **Ephemeral Git Harness:** Integration suite creating temporary Git repositories via `tempfile` to verify `promote`, `demote --cascade`, `demote --restore`, `contract-diff`, worktree `sweep` pre-revert hashing, BLAKE3 audit chain tamper detection, `in-toto` signature rejection, behavioral contract test suites, and plugin timeout recovery end-to-end.
+* **Ephemeral Git Harness:** Integration suite creating temporary Git repositories via `tempfile` to verify `check` auto-refresh/CI parity of `REPO_MAP.md`, `preset create|validate`, `promote`, `demote --cascade`, `demote --restore` pre-checkout diff hashing and `max(current, target)` approval gating, `contract-diff`, worktree `sweep` pre-revert hashing, BLAKE3 + `head.sig` audit chain tamper detection, `in-toto` signature rejection, behavioral contract test suites, and plugin timeout recovery end-to-end.
```

```diff
--- a/lasagna.whitepaper.md
+++ b/lasagna.whitepaper.md
@@ -414,7 +414,7 @@
 | **4** | **Semantic & Purity** | Compiler Delegate + AST | `1–5 s` | Native compiler pass (`tsc`/`cargo`/`go vet`/`mypy`) + AST purity checks in `core/`. |
 | **5** | **Behavioral** | Graph & Contract Tests | `2–15 s` | Behavioral contract test suites, reachability BFS, phase-gated integration suites. |
-| **6** | **Diff & Scope** | Git Head Inspection | `< 15 ms` | Git diff verification against base commit; control-plane & audit-ledger lock enforcement; pre-sweep forensic hashing; residual file cleanup. |
+| **6** | **Diff & Scope** | Git Head Inspection | `< 15 ms` | Git diff verification against base commit; control-plane, `REPO_MAP.md`, and audit-ledger lock enforcement; pre-sweep forensic hashing; residual file cleanup. |
```

```diff
--- a/examples/lasagna.yaml
+++ b/examples/lasagna.yaml
@@ -89,7 +89,8 @@
     require_loud_sentinels: true       # todo!(), unimplemented!(), NotImplementedError
     enforce_stub_until: true           # Expired `// stub-until: P<n>` -> Exit 4
-    require_pragma_reason: true        # `// lasagna-ignore: RULE (reason: ...)` -> INVALID_PRAGMA if empty
+    require_pragma_reason: true        # `// lasagna-ignore: RULE (reason: ..., until: P<n>)` -> INVALID_PRAGMA
+    require_pragma_until: true         # Rejects open-ended suppressions and any active pragma at P7
```

Three final micro-hunks close the last dangling references (`DemoteOpts` definition, `cmd-scaffolder` index comment, and L2 pragma expiry):

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -111,7 +111,7 @@
 │   ├── ctx-bpe/                 # tiktoken BPE counter, signature stripper, bloat profiler
 │   ├── sync-harnesses/          # AGENTS.md / CLAUDE.md / .cursor fenced block injector
-│   └── cmd-scaffolder/          # init, add domain/contract, codegen, REPO_MAP.md generator
+│   └── cmd-scaffolder/          # init, preset, add domain/contract, codegen, REPO_MAP.md generator
```

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -544,6 +544,7 @@
     fn on_transitioned(&self, event: TransitionEvent) -> Result<(), PluginErr>;
 }
+pub struct DemoteOpts { pub mode: DemoteMode, pub reason: String, pub forced: bool }
```

```diff
--- a/lasagna.whitepaper.md
+++ b/lasagna.whitepaper.md
@@ -410,7 +410,7 @@
 | **1** | **Structural** | Filesystem & YAML scan | `< 5 ms` | Whitelist topology, depth $\le 3$, `manifest.yaml` schema, no empty layers or banned filenames. |
-| **2** | **Lexical & Token** | BPE Tokenizer + Regex | `< 15 ms` | Token caps; `NoSilentSlop` AST inspection; expired `// stub-until` sentinels. |
+| **2** | **Lexical & Token** | BPE Tokenizer + Regex | `< 15 ms` | Token caps; `NoSilentSlop` AST inspection; expired `// stub-until` sentinels and `// lasagna-ignore` pragmas. |
```

That covers 100% of all five files—no dangling `lasagna map` references, no schema/config drift, and no remaining audit blind spots.