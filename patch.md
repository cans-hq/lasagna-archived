**`x = 4` parts.**
- **Part 1/4:** Root governance (`lasagna.yaml`, `lasagna.lock`, `AGENTS.md`), Cargo workspace + `min-res` profile, `justfile`, CI/CD.
- **Part 2/4:** `contracts/*` + `domains/*` (`P0` manifests & `AGENT.md`s).
- **Part 3/4:** `apps/*`, `platform/*`, `frontend/*`, `infra/*` (`P0` manifests).
- **Part 4/4:** `plugins/*` (all 11 `P0` manifests), `REPO_MAP.md`, `.lasagna/` bootstrap, P0 verification script.

No `.rs` files in P0 (`0-LOC` and premature code are banned at `P0`). `Cargo.toml` keeps `members = []` until `P1` unlocks `contracts/*`.

---

### Part 1/4 — Root Governance, `justfile`, CI/CD & Min-Resource Profile

#### 1. `Cargo.toml`
```toml
[workspace]
resolver = "2"
# P0 = zero code. Uncomment crates incrementally at P1 (contracts) and P2 (domains/plugins/apps).
members = [
  # "contracts/kernel-ir",
  # "contracts/plugin-abi",
  # "domains/pipeline",
  # "domains/plugin-registry",
  # "domains/sandbox",
  # "domains/containment",
  # "apps/cli",
  # "apps/mcp-server",
  # "platform/cache",
  # "platform/telemetry",
]

[workspace.package]
version = "0.1.0"
edition = "2021"
license = "Apache-2.0"

[workspace.dependencies]
clap = { version = "4.5.20", features = ["derive"] }
ignore = "0.4.23"
rayon = "1.10.0"
tree-sitter = "0.24.4"
petgraph = "0.6.5"
tiktoken-rs = "0.6.0"
blake3 = "1.5.5"
bincode = "1.3.3"
gix = { version = "0.68.0", default-features = false, features = ["status", "revision", "blob-diff"] }
serde = { version = "1.0.215", features = ["derive"] }
serde_yml = "0.0.12"
serde_json = "1.0.133"
minijinja = "2.5.0"
uuid = { version = "1.11.0", features = ["v7"] }
globset = "0.4.15"

# Minimum-resource profile: minimal RAM, zero debug symbols, single codegen unit, no incremental cache bloat
[profile.min-res]
inherits = "dev"
opt-level = 0
debug = 0
strip = "debuginfo"
debug-assertions = false
overflow-checks = false
lto = false
panic = "abort"
incremental = false
codegen-units = 1

[profile.release-min]
inherits = "release"
opt-level = "s"
debug = 0
strip = true
lto = "thin"
codegen-units = 1
panic = "abort"
```

---

#### 2. `lasagna.yaml`
```yaml
schema_version: 1

topology:
  max_depth: 3
  enforce_strict_whitelist: true
  reject_symlinks_and_hardlinks:
    enabled: true
    scope: git_tracked_only
  root_allowlist:
    - "lasagna.yaml"
    - "lasagna.lock"
    - "Cargo.toml"
    - "Cargo.lock"
    - "justfile"
    - ".cargo/**"
    - ".github/**"
    - ".gitignore"
    - "README*"
    - "LICENSE*"
    - "REPO_MAP.md"
    - "AGENTS.md"
  banned_filenames:
    - ".gitkeep"
  case_insensitive_collision_check: true
  barrel_policy: domain_root_only
  legacy_paths: []

  flat_max_loc: 500
  dir_required_loc: 800
  max_loc_per_unit: 8000
  reject_zero_loc_files: true

  yaml_strict:
    deny_unknown_fields: true
    reject_duplicate_keys: true
    reject_anchors_aliases: true

  file_limits:
    dir_layer:
      min: 2
      min_exempt_layers: [ports, assets, tests, adapters]
      max: 8
    contract_max: 8
    tests_max: 20

  units:
    unit_roots:
      "domains/*": { from_manifest: true }
      "contracts/*": { kind: contract }
      "plugins/*": { kind: plugin }
      "apps/*": { kind: app }
      "platform/*": { kind: platform }
      "frontend/*": { kind: frontend }
      "infra/*": { kind: infra }
    core: [apps, frontend, domains, contracts, platform, packages, infra]
    extensions: plugins

  naming:
    flat_pattern: "{unit}.{layer}.{ext}"
    fakes_dir: "adapters/fakes"
    test_tiers:
      smoke: "*.smoke.*"
      flow: "*.flow.*"
      unit: "*.unit.*"
      prop: "*.prop.*"
      integration: "*.integration.*"
      e2e: "*.e2e.*"

  defaults:
    domain:
      allowed_layers: [flow, core, ports, adapters, tests]
      layout: { flow: flat, core: dir, ports: flat, adapters: dir, tests: dir }
    kernel:
      allowed_layers: [flow, core, ports, adapters, tests]
      layout: dir
    plugin:
      allowed_layers: [core, assets, tests]
      layout: dir
    contract:
      allowed_layers: [idl, gen, tests]
      layout: dir
    app:
      allowed_layers: [routes, workers, wiring, tests]
      max_depth: 5
      layout: flat
    frontend:
      allowed_layers: [routes, components, hooks, tests]
      max_depth: 5
      layout: dir
    platform:
      allowed_layers: [core, adapters, tests]
      layout: dir
    package:
      allowed_layers: [core, tests]
      layout: flat
    infra:
      allowed_layers: [manifests, charts, tests]
      layout: flat
      enforce_flat_pattern: false

  banned_stems: [utils, helpers, common, misc, shared, temp, scratch, debug]
  banned_patterns:
    - "^.*(_v\\d+|_old|_copy|\\.bak)$"
    - "^.*\\.tmp$"
  exemptions:
    codegen:
      paths: ["contracts/*/gen/**"]
      bypass_depth: true

contracts:
  default_mode: domain_federated
  default_max_dependents: 8
  enforce_consumer_parity: true
  modes:
    consumer_driven: { max_dependents: 4 }
    hub_and_spoke: { max_dependents: unlimited, require_additive_only: true }
    domain_federated: { max_dependents: 8 }

namespaces:
  enforce_ownership: true
  locks:
    tables: true
    cache_prefix: true
    events: true
    routes: true
    env: true
    reject_phantom_claims: true
  forbidden_targets:
    - source: "domains/*/flow/**"
      pattern: "adapters/fakes/**"
      except: ["domains/*/tests/**"]
      severity: error

reachability:
  production_unit_kinds: [app, frontend, contract]
  extra_production_roots: []
  test_roots: ["*/tests/**"]
  honor_dynamic_entrypoints: true
  external_roots: {}

token_budget:
  tokenizer: cl100k_base
  warn_threshold: 0.8
  caps:
    per_file: 3000
    agent_spec: 600
    task_pack: 12000
    state_footer: 250
    sync_fence: 400
  context_packing:
    default_tier: auto
    tier_fallback: true
    allow_focus_tree_shake: true
    strip_unreferenced_symbols: true
    strip_private_impls: true
    overflow_action: error

ast_rules:
  rule_of_three:
    enabled: true
    scope_layer: core
    min_domains: 3
    min_ast_nodes: 40
  anti_slop:
    pragma_until_semantics: exclusive
    max_pragma_horizon_phases: 1
    non_suppressible_rules:
      - NO_SILENT_SLOP
      - DAG_CYCLE_DETECTED
      - CROSS_DOMAIN_IMPORT
      - ABI_PIN_MISMATCH
      - CONTAINMENT_VIOLATION
  semantic_drift:
    enabled: true
    fuzzy_max_distance: 2
    fuzzy_min_word_length: 5
    targets: [contracts_exports, owns_tables, owns_events, owns_routes, owns]
    synonyms:
      - [db, database, storage]
      - [api, endpoint, route]

lifecycle:
  plugin: lifecycle-sdd
  preset: "local:builtin/sdd-5"
  enforce_monotonic_tightening: true
  inherit_lower_phase_rules: true
  promote_requires_full_completion: true
  phase_overrides:
    P0:
      approval: Auto
      write_rules:
        - { target: "{unit_root}/manifest.yaml|{unit_root}/AGENT.md", access: Writable }
        - { target: "**", access: Forbidden }
      ast_rules:
        - { target: "**", kind: ZeroCrossDomainImports }
        - { target: "**", kind: NoPreShipCompatShims }
        - { target: "**", kind: NoWireAliases }
      ci_plan: { stages: [0, 1, 2, 6], test_globs: [], app_mount_policy: Forbidden, strict: false }
    P1:
      approval: Signed
      write_rules:
        - { target: "contracts/{unit}/**", access: Writable }
        - { target: "Cargo.toml", access: Writable }
        - { target: "domains/**|apps/**|plugins/**", access: Forbidden }
      ast_rules:
        - { target: "contracts/**", exclude: "contracts/*/tests/**|contracts/*/gen/**", kind: NoFunctionBodies }
        - { target: "contracts/**", exclude: "contracts/*/tests/**|contracts/*/gen/**", kind: NoBranchingOrDefaults }
        - { target: "contracts/**", exclude: "contracts/*/tests/**|contracts/*/gen/**", kind: NoUntypedEscapeHatches }
        - { target: "**", kind: NoWireAliases }
      quarantine: { min_upstream_phase: P1, allow_fake_fallback: true }
      ci_plan: { stages: [0, 1, 2, 3, 4, 6], test_globs: [], app_mount_policy: Forbidden, strict: false }
    P2:
      approval: Auto
      write_rules:
        - { target: "contracts/{unit}/**", access: AdditiveContractOnly }
        - { target: "{unit_root}/**", access: Writable }
        - { target: "apps/**", access: Writable }
      ast_rules:
        - { target: "flow/**", kind: ZeroStubs }
        - { target: "flow/**", kind: MaxCognitiveComplexity, value: 8 }
        - { target: "flow/**", kind: NoErrorErasure }
        - { target: "flow/**", kind: NoIoInLoops }
        - { target: "core/**", kind: StubOnlyWithSentinel }
        - { target: "core/**", kind: MaxStubsPerFile, value: 5 }
        - { target: "**", kind: NoSilentSlop }
        - { target: "tests/**", kind: RequireDeterministicTests }
      quarantine: { min_upstream_phase: P1, allow_fake_fallback: true }
      ci_plan: { stages: [0, 1, 2, 3, 4, 5, 6], test_globs: ["*.smoke.*", "*.flow.*"], app_mount_policy: DevFlagged, strict: false }
    P3:
      approval: Auto
      write_rules:
        - { target: "contracts/{unit}/**", access: Writable }
        - { target: "{unit_root}/**", access: Writable }
        - { target: "apps/**", access: Writable }
      ast_rules:
        - { target: "flow/**|core/**|adapters/**", kind: ZeroStubs }
        - { target: "core/**", kind: PureOnly }
        - { target: "core/**", kind: RequirePureValueSignatures }
        - { target: "ports/**", kind: RequireValidPortBoundaries }
        - { target: "adapters/**", kind: EnforceNamespaceOwnership }
        - { target: "adapters/**", kind: RequireBoundedIo }
        - { target: "**", kind: RequireBehavioralContractPass }
        - { target: "**", kind: FreezeBaseline }
      quarantine: { min_upstream_phase: P3, allow_fake_fallback: false }
      ci_plan: { stages: [0, 1, 2, 3, 4, 5, 6], test_globs: ["*.unit.*", "*.prop.*", "*.integration.*"], app_mount_policy: Staging, strict: false }
    P4:
      approval: Signed
      write_rules:
        - { target: "contracts/**|Cargo.toml|Cargo.lock", access: Locked }
        - { target: "{unit_root}/**", access: Writable }
        - { target: "apps/**|tests/**", access: Writable }
      ast_rules:
        - { target: "**", kind: ZeroStubs }
        - { target: "**", kind: RequireReachabilityBfs }
        - { target: "**", kind: RequirePinnedDependencies }
        - { target: "core/**", kind: RuleOfThreeClones }
        - { target: "**", kind: ZeroDeadExports }
        - { target: "**", kind: ZeroUnusedDeps }
        - { target: "{unit_root}/**", kind: ZeroBaselinedDebt }
        - { target: "{unit_root}/**", kind: MaxPragmasPerUnit, value: 3 }
        - { target: "**", kind: ZeroPhantomOwnership }
        - { target: "**", kind: StrictSingleFileDir }
      quarantine: { min_upstream_phase: P4, allow_fake_fallback: false }
      ci_plan: { stages: [1, 2, 3, 4, 5, 6], test_globs: ["*"], app_mount_policy: Production, strict: true }

containment:
  isolation:
    env_scrub: ["LD_*", "DYLD_*", "NODE_OPTIONS", "PYTHONPATH", "RUSTFLAGS"]
  negative_invariants:
    required: true
    anchor: "Negative Invariants"
  hard_control_locks:
    - ".git/**"
    - ".lasagna/**"
    - "lasagna.yaml"
    - "lasagna.lock"
    - "AGENTS.md"
  sync:
    fence_begin: "<!-- lasagna:begin -->"
    fence_end: "<!-- lasagna:end -->"
    targets:
      - { file: "AGENTS.md", strategy: fenced_replace }
  sweep:
    non_destructive: true
    quarantine_dir: ".lasagna/quarantine"
    revert_out_of_scope: true
    auto_purge_patterns:
      - "**/*_v2.*"
      - "**/*_copy.*"
      - "**/*_old.*"
      - "**/*.bak"
      - "**/scratch.*"
      - "**/temp.*"

languages:
  rust:
    token_multiplier: 1.4
    isolation_env: {}
    file_extensions: [".rs"]
    ast_parser: tree-sitter-rust
    resolver_config: Cargo.toml
    compiler_delegate: ["cargo", "check", "--message-format=json"]
    strict_compiler_flags: ["--all-targets", "--", "-D", "warnings"]
    test_delegate: ["cargo", "test", "--", "--format=json"]
    stub_sentinels: ["todo!()", "unimplemented!()", "Err(NotImplemented)"]
    untyped_escapes: ["dyn Any", "Box<dyn Any>"]
    purity_banned_in_core:
      - "std::fs"
      - "std::net"
      - "std::time::SystemTime"
      - "std::env"
      - "unwrap("
      - "expect("
      - "unsafe "
      - "static mut"
      - "std::mem::transmute"
      - "include!("
      - "#[path"

plugins:
  lockfile: lasagna.lock
  index_cache: .lasagna/plugins.idx
  remote:
    allowed_schemes: [github, git+https, https]
    require_immutable_rev: true
    enforce_offline_runtime: true
    timeout_ms: 15000
    download_dir: .lasagna/cache/sources
  sandbox:
    stdio_process_timeout_ms: 10000
  builtin_enabled:
    - lang-rust
    - lang-typescript
    - lang-go
    - lang-python
    - lifecycle-sdd
    - rule-topology
    - rule-dag-purity
    - ctx-bpe
    - sync-harnesses
    - cmd-scaffolder
    - codegen-idl
  external_enabled: []

pipeline:
  fail_fast: true
  l4_l5_max_workers: "1"
  affected_pruning: true
  baseline_ratchet: .lasagna/baseline.json

platform:
  cache_dir: .lasagna/cache
  hash_algorithm: blake3
  serialization: bincode
  invalidation_triggers:
    - lasagna.yaml
    - lasagna.lock
    - .lasagna/baseline.json
    - Cargo.toml
    - Cargo.lock

telemetry:
  default_format: tty
  sarif_taxonomies: [CWE, SOC2, ISO27001]
  mcp:
    transport: stdio
    sse_bind: "127.0.0.1:7420"
  audit_log: .lasagna/audit/events.jsonl
  allowed_signers: .lasagna/allowed_signers

reporting:
  output: null
  output_dir: .lasagna/reports
  filename_template: "report-{command}-{scope}-{trace_id}.{ext}"
  atomic_write: true
  create_parent_dirs: true
  max_bytes: 10485760
  allow_out_of_scope: false
  pagination:
    default_page_size: 50
    max_page_size: 500
    bypass_on_file_output: true
    bypass_for_sarif: true
  state_footer: auto
```

---

#### 3. `lasagna.lock`
```yaml
schema_version: 1
presets:
  sdd-5:
    source: "local:builtin/sdd-5"
    sha256: "0000000000000000000000000000000000000000000000000000000000000000"
plugins: {}
```

---

#### 4. `AGENTS.md`
```markdown
# AGENTS.md — LASAGNA Self-Hosted Kernel Protocol

> **Zero-Context Rule:** `lasagna-cli` eats its own dogfood. Follow L0–L6 rules literally. Zero direct imports between `domains/*` or between `plugins/*`.

<!-- lasagna:begin -->
- **Active Phase:** `P0` (Discovery). Zero `.rs` files, zero `0-LOC` placeholders, zero `.gitkeep`.
- **Writable in P0:** Only `{unit_root}/manifest.yaml` and `{unit_root}/AGENT.md` (strictly `domain` & `kernel` units; NEVER `contract`/`infra`).
- **DAG Law:** `domains/*` and `plugins/*` bind ONLY via `contracts/kernel-ir` and `contracts/plugin-abi`.
- **Resource Profile:** Default `LASAGNA_RES=min` (`just check`, `just build`).
<!-- lasagna:end -->

## Negative Invariants
- **NEVER** hand-edit `lasagna.yaml`, `lasagna.lock`, or `.lasagna/**` once initialized.
- **NEVER** create empty files (`0-LOC`) or `.gitkeep`.
- **NEVER** add dependencies between two `domains/*` crates or two `plugins/*` crates.
- **NEVER** leak `core/` or `ports/` as `pub mod` in `domains/*/lib.rs` (only `flow` and `adapters`).
```

---

#### 5. `justfile` (Min-Resource Default + Max Override)
```just
set shell := ["bash", "-euo", "pipefail", "-c"]

# Resource profiles:
#   LASAGNA_RES=min (default): 1 build job, 1 rayon thread, no debuginfo, no incremental cache (~300MB RAM cap)
#   LASAGNA_RES=max          : full host cores, standard dev profile
export LASAGNA_RES := env("LASAGNA_RES", "min")

cargo_profile := if LASAGNA_RES == "min" { "min-res" } else { "dev" }
cargo_jobs    := if LASAGNA_RES == "min" { "1" } else { "0" }
rayon_threads := if LASAGNA_RES == "min" { "1" } else { "0" }
cargo_inc     := if LASAGNA_RES == "min" { "0" } else { "1" }

export CARGO_BUILD_JOBS := cargo_jobs
export CARGO_INCREMENTAL := cargo_inc
export RAYON_NUM_THREADS := rayon_threads

default:
    @just --list

# P0 structural sanity before `lasagna` binary compiles (P0 has zero Rust code)
p0-verify:
    @echo "[P0] Checking zero symlinks, zero 0-LOC files, zero .gitkeep, YAML hygiene..."
    @if find . -maxdepth 5 -not -path './.git*' -type l | grep -q .; then echo "FAIL: symlink detected"; exit 1; fi
    @if find . -maxdepth 5 -not -path './.git*' -name '.gitkeep' | grep -q .; then echo "FAIL: .gitkeep banned"; exit 1; fi
    @if find . -maxdepth 5 -not -path './.git*' -not -path './.lasagna*' -type f -empty | grep -q .; then echo "FAIL: 0-LOC empty file detected"; exit 1; fi
    @for d in domains/*; do test -f "$$d/manifest.yaml" && test -f "$$d/AGENT.md" || { echo "FAIL: missing control file in $$d"; exit 1; }; grep -q "## Negative Invariants" "$$d/AGENT.md" || { echo "FAIL: missing Negative Invariants in $$d/AGENT.md"; exit 1; }; done
    @for c in contracts/*; do test -f "$$c/manifest.yaml" || { echo "FAIL: missing manifest in $$c"; exit 1; }; ! test -f "$$c/AGENT.md" || { echo "FAIL: contract $$c forbids AGENT.md"; exit 1; }; done
    @echo "[P0] PASS (RES={{LASAGNA_RES}})"

# Build workspace using selected resource profile (active P1+)
build:
    @echo "[build] profile={{cargo_profile}} jobs={{cargo_jobs}} inc={{cargo_inc}}"
    cargo check --workspace --profile {{cargo_profile}}

# Release build (size/RAM conservative when LASAGNA_RES=min)
build-release:
    cargo build --release {{ if LASAGNA_RES == "min" { "--profile release-min" } else { "" } }}

# Run tests with bounded parallelism
test:
    cargo test --workspace --profile {{cargo_profile}} -- --test-threads={{ if LASAGNA_RES == "min" { "1" } else { "4" } }}

# Self-hosted LASAGNA governance check (falls back to p0-verify until binary exists)
check scope="global":
    @if [ -x ./target/{{cargo_profile}}/lasagna ] || command -v lasagna >/dev/null 2>&1; then \
        LASAGNA_BIN=$$(command -v lasagna || echo "./target/{{cargo_profile}}/lasagna"); \
        $$LASAGNA_BIN check --scope {{scope}} --strict; \
    else \
        just p0-verify; \
    fi

# Verify zero cross-domain or cross-plugin crate edges (P1+)
dag-tree:
    @cargo tree --workspace --depth 2

# Promote unit phase
promote unit phase:
    cargo run --profile {{cargo_profile}} -p cli -- promote {{unit}} {{phase}} --dry-run

# Clean cargo artifacts to reclaim disk on min-res runners
clean-lean:
    cargo clean
    rm -rf .lasagna/cache/*
```

---

#### 6. `.github/workflows/ci.yml`
```yaml
name: lasagna-ci

on:
  push:
    branches: [main]
  pull_request:

concurrency:
  group: ${{ github.workflow }}-${{ github.ref }}
  cancel-in-progress: true

env:
  LASAGNA_RES: min
  CARGO_TERM_COLOR: always
  CARGO_INCREMENTAL: "0"
  CARGO_BUILD_JOBS: "1"
  RAYON_NUM_THREADS: "1"

jobs:
  verify:
    name: Phase Gate (${{ env.LASAGNA_RES }})
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
        with:
          fetch-depth: 2

      - uses: extractions/setup-just@v2

      - name: P0 Structural & Control-Plane Gate
        run: just p0-verify

      - name: Check Active Rust Members
        id: members
        run: |
          if grep -qE '^\s*"(contracts|domains|apps|plugins|platform)/' Cargo.toml; then
            echo "has_crates=true" >> "$GITHUB_OUTPUT"
          else
            echo "has_crates=false" >> "$GITHUB_OUTPUT"
          fi

      - uses: dtolnay/rust-toolchain@stable
        if: steps.members.outputs.has_crates == 'true'
        with:
          profile: minimal

      - uses: Swatinem/rust-cache@v2
        if: steps.members.outputs.has_crates == 'true'
        with:
          save-if: ${{ github.ref == 'refs/heads/main' }}

      - name: Build & Test (min-res profile)
        if: steps.members.outputs.has_crates == 'true'
        run: |
          just build
          just test

      - name: Self-Hosted LASAGNA Check
        if: steps.members.outputs.has_crates == 'true'
        run: just check global
```

---

Say **`next`** (or **`2`**) for **Part 2/4** (`contracts/*` and `domains/*` `P0` manifests + `AGENT.md`s).

### Part 2/4 — `contracts/*` & `domains/*` (`P0` Boundaries)

`contracts/*` forbid `AGENT.md` (§5.1). `domains/*` (`kind: kernel`) require `manifest.yaml` + `AGENT.md` with `## Negative Invariants`. `domains/*` use `contract_mode: consumer` because `contracts/` only houses `kernel-ir` and `plugin-abi` (no `contracts/pipeline` etc.).

---

#### 1. `contracts/kernel-ir/manifest.yaml`
```yaml
id: kernel-ir
kind: contract
language: rust
contract_mode: owned
reachability:
  discovery: static
allowed_layers: [idl, gen, tests]
layout: dir
phase: P0
owns:
  - workspace-snapshot-ir
  - parsed-module-ir
  - lifecycle-schema-ir
  - diagnostic-audit-ir
depends_on: []
phase_anchors: {}
```

#### 2. `contracts/plugin-abi/manifest.yaml`
```yaml
id: plugin-abi
kind: contract
language: rust
contract_mode: owned
reachability:
  discovery: static
allowed_layers: [idl, gen, tests]
layout: dir
phase: P0
owns:
  - language-plugin-abi
  - rule-plugin-abi
  - lifecycle-plugin-abi
  - context-plugin-abi
  - sync-plugin-abi
  - codegen-plugin-abi
  - command-plugin-abi
depends_on:
  - contract_id: contracts.kernel-ir
    pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000"
phase_anchors: {}
```

---

#### 3. `domains/pipeline/manifest.yaml`
```yaml
id: pipeline
kind: kernel
language: rust
contract_mode: consumer
implements: contracts.kernel-ir
reachability:
  discovery: static
allowed_layers: [flow, core, ports, adapters, tests]
layout: dir
phase: P0
owns:
  - l0-l6-orchestration
  - workspace-snapshot-builder
  - tree-sitter-query-pool
depends_on:
  - contract_id: contracts.kernel-ir
    pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000"
  - contract_id: contracts.plugin-abi
    pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000"
quarantined_fakes: {}
phase_anchors: {}
```

#### 4. `domains/pipeline/AGENT.md`
```markdown
# AGENT.md — `domains/pipeline`

Owns the L0–L6 fail-fast verification pipeline, `WorkspaceSnapshot` assembly, `rayon` worker orchestration, and native `tree-sitter` CST query pool.

- **Public surface (`lib.rs`):** Export `pub mod flow;` and `pub mod adapters;` ONLY. Keep `core/` and `ports/` crate-private.
- **Zero hardcoded stacks:** Never hardcode language syntax, lifecycle phase names, or rule logic; dispatch via `contracts/plugin-abi`.
- **Latency SLA:** L0–L2 `< 35ms`, L3 warm `< 50ms` (50k LOC). Use `gix` for read-only repo state, thread-local `tree-sitter::Parser`s, and bounded `l4_l5_max_workers`.

## Negative Invariants
- **NEVER** import `domains/plugin-registry`, `domains/sandbox`, `domains/containment`, or `plugins/*`.
- **NEVER** execute `sh -c` / `bash -c` for compiler or test delegates.
- **NEVER** run `std::fs`, `std::net`, `std::env`, `unsafe`, or `unwrap()` inside `core/`.
- **NEVER** leak next-phase lookahead rules into `check`; evaluate strictly `manifest.phase` (cumulative `P0..P_k`).
```

---

#### 5. `domains/plugin-registry/manifest.yaml`
```yaml
id: plugin-registry
kind: kernel
language: rust
contract_mode: consumer
implements: contracts.plugin-abi
reachability:
  discovery: static
allowed_layers: [flow, core, ports, adapters, tests]
layout: dir
phase: P0
owns:
  - plugin-discovery-index
  - lockfile-sha-abi-verifier
  - dynamic-command-router
depends_on:
  - contract_id: contracts.kernel-ir
    pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000"
  - contract_id: contracts.plugin-abi
    pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000"
quarantined_fakes: {}
phase_anchors: {}
```

#### 6. `domains/plugin-registry/AGENT.md`
```markdown
# AGENT.md — `domains/plugin-registry`

Owns plugin/preset `SourceUri` validation, `.lasagna/plugins.idx` indexing, `lasagna.lock` SHA-256 + SemVer ABI verification, and `cmd-*` / hook dispatch.

- **Public surface (`lib.rs`):** Export `pub mod flow;` and `pub mod adapters;` ONLY. Keep `core/` and `ports/` crate-private.
- **URI law:** Require 40-char commit SHA (`github:`, `git+https:`) or `sha256:` (`https:`). Reject floating refs (`main`, `latest`, tags) with Exit 7.
- **Offline check law:** Network fetches allowed ONLY in `plugin add|fetch` and `preset add|update`. Verification pipelines run strictly offline.

## Negative Invariants
- **NEVER** import `domains/pipeline`, `domains/sandbox`, `domains/containment`, or `plugins/*`.
- **NEVER** load or execute a plugin whose SHA-256 or ABI major version mismatches `lasagna.lock` (Exit 7).
- **NEVER** allow plugin `cmd-*` registration to shadow reserved CLI verbs (`check`, `ctx`, `promote`, `demote`, `sweep`, `init`, `mcp`).
- **NEVER** put `std::fs`, `std::net`, or `unsafe` inside `core/`.
```

---

#### 7. `domains/sandbox/manifest.yaml`
```yaml
id: sandbox
kind: kernel
language: rust
contract_mode: consumer
implements: contracts.plugin-abi
reachability:
  discovery: static
allowed_layers: [flow, core, ports, adapters, tests]
layout: dir
phase: P0
owns:
  - default-deny-capability-guard
  - batch-jsonrpc-stdio-transport
  - sigkill-timeout-supervisor
depends_on:
  - contract_id: contracts.kernel-ir
    pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000"
  - contract_id: contracts.plugin-abi
    pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000"
quarantined_fakes: {}
phase_anchors: {}
```

#### 8. `domains/sandbox/AGENT.md`
```markdown
# AGENT.md — `domains/sandbox`

Owns default-deny plugin capability enforcement (`fs_read`, `fs_write`, `exec`, `net`), single-spawn batch JSON-RPC 2.0 over stdio, `env_scrub`, and `SIGKILL` timeout supervision.

- **Public surface (`lib.rs`):** Export `pub mod flow;` and `pub mod adapters;` ONLY. Keep `core/` and `ports/` crate-private.
- **Single-spawn batching:** Send all target `ParsedModule`s in one JSON-RPC batch per plugin invocation.
- **Timeout:** Kill lingering stdio child processes at `stdio_process_timeout_ms` (`10000ms` default) and exit `7`.

## Negative Invariants
- **NEVER** import `domains/pipeline`, `domains/plugin-registry`, `domains/containment`, or `plugins/*`.
- **NEVER** spawn one stdio plugin process per file.
- **NEVER** invoke `sh -c` or pass unscrubbed `LD_*`, `DYLD_*`, `NODE_OPTIONS`, `PYTHONPATH`, `RUSTFLAGS`.
- **NEVER** allow `rule-*` or `ctx-*` hooks write, exec, or network capabilities.
```

---

#### 9. `domains/containment/manifest.yaml`
```yaml
id: containment
kind: kernel
language: rust
contract_mode: consumer
implements: contracts.kernel-ir
reachability:
  discovery: static
allowed_layers: [flow, core, ports, adapters, tests]
layout: dir
phase: P0
owns:
  - git-scope-diff-guard
  - non-destructive-quarantine-sweep
  - signed-promote-demote-anchors
depends_on:
  - contract_id: contracts.kernel-ir
    pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000"
  - contract_id: contracts.plugin-abi
    pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000"
quarantined_fakes: {}
phase_anchors: {}
```

#### 10. `domains/containment/AGENT.md`
```markdown
# AGENT.md — `domains/containment`

Owns L0 hard-lock integrity, L6 `--scope` diff verification, `legacy_paths` expansion blocks, non-destructive `.lasagna/quarantine/` sweeps, `.lasagna/.lock` transactional `promote`/`demote`, and `ssh-keygen -Y verify` signature checks.

- **Public surface (`lib.rs`):** Export `pub mod flow;` and `pub mod adapters;` ONLY. Keep `core/` and `ports/` crate-private.
- **Read vs Mutate:** Use in-process `gix` for read-only diff/status; delegate checkout/commit mutations to system `git`.
- **Non-destructive sweep:** Capture `pre_blake3` and move violating/debris files to `.lasagna/quarantine/<ts>/` (never hard-delete).

## Negative Invariants
- **NEVER** import `domains/pipeline`, `domains/plugin-registry`, `domains/sandbox`, or `plugins/*`.
- **NEVER** execute `promote`/`demote` to or from a `Signed` phase without valid `.lasagna/allowed_signers` verification.
- **NEVER** run `demote --restore` without capturing `pre_restore_diff_hash`, `ArtifactRef`s, and preserving `manifest.yaml`.
- **NEVER** allow net-new files inside `legacy_paths` or out-of-scope `--output` writes without `--allow-out-of-scope-write`.
```

---

Say **`next`** for **Part 3/4** (`apps/*`, `platform/*`, `frontend/*`, `infra/*` `P0` manifests).
### Part 3/4 — `apps/*`, `platform/*`, `frontend/*`, `infra/*` (`P0` Boundaries)

`AGENT.md` is optional for `app`/`platform`/`frontend` and forbidden for `infra` (§5.1)—omitted here to stay lean. `infra/runtime/` matches the `"infra/*"` `unit_roots` glob in `lasagna.yaml`.

> **Heads-up:** `frontend/web` declares `language: typescript`. Before running `lasagna check` in P1+, add the `typescript` block from `examples/lasagna.yaml` under `languages:` in `lasagna.yaml` (omitted in Part 1/4 to keep the Rust-only P0 kernel config lean). Same for `infra/runtime` (`language: rust` placeholder or add a `yaml`/`hcl` profile later).

---

#### 1. `apps/cli/manifest.yaml`
```yaml
id: cli
kind: app
language: rust
contract_mode: consumer
implements: contracts.kernel-ir
reachability:
  discovery: static
allowed_layers: [routes, workers, wiring, tests]
layout: flat
phase: P0
owns:
  - cli-entrypoint
  - builtin-plugin-bootstrap
  - report-sink-router
depends_on:
  - contract_id: contracts.kernel-ir
    pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000"
  - contract_id: contracts.plugin-abi
    pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000"
quarantined_fakes: {}
phase_anchors: {}
```

#### 2. `apps/mcp-server/manifest.yaml`
```yaml
id: mcp-server
kind: app
language: rust
contract_mode: consumer
implements: contracts.kernel-ir
reachability:
  discovery: static
allowed_layers: [routes, workers, wiring, tests]
layout: flat
phase: P0
owns:
  - mcp-jsonrpc-transport
  - mcp-tool-bindings
depends_on:
  - contract_id: contracts.kernel-ir
    pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000"
  - contract_id: contracts.plugin-abi
    pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000"
quarantined_fakes: {}
phase_anchors: {}
```

---

#### 3. `platform/cache/manifest.yaml`
```yaml
id: cache
kind: platform
language: rust
contract_mode: consumer
implements: contracts.kernel-ir
reachability:
  discovery: static
allowed_layers: [core, adapters, tests]
layout: dir
phase: P0
owns:
  - blake3-bincode-ir-store
  - compiled-lifecycle-cache
depends_on:
  - contract_id: contracts.kernel-ir
    pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000"
quarantined_fakes: {}
phase_anchors: {}
```

#### 4. `platform/telemetry/manifest.yaml`
```yaml
id: telemetry
kind: platform
language: rust
contract_mode: consumer
implements: contracts.kernel-ir
reachability:
  discovery: static
allowed_layers: [core, adapters, tests]
layout: dir
phase: P0
owns:
  - telemetry-sink-adapter
  - sarif-2-1-0-emitter
  - audit-jsonl-writer
depends_on:
  - contract_id: contracts.kernel-ir
    pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000"
quarantined_fakes: {}
phase_anchors: {}
```

---

#### 5. `frontend/web/manifest.yaml`
```yaml
id: web
kind: frontend
language: typescript
contract_mode: consumer
implements: contracts.kernel-ir
reachability:
  discovery: static
allowed_layers: [routes, components, hooks, tests]
layout: dir
phase: P0
owns:
  - workspace-hud-ui
depends_on:
  - contract_id: contracts.kernel-ir
    pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000"
quarantined_fakes: {}
phase_anchors: {}
```

---

#### 6. `infra/runtime/manifest.yaml`
```yaml
id: runtime
kind: infra
language: rust
contract_mode: consumer
reachability:
  discovery: static
allowed_layers: [manifests, charts, tests]
layout: flat
phase: P0
owns:
  - ci-container-specs
depends_on: []
quarantined_fakes: {}
phase_anchors: {}
```

---

Say **`next`** for **Part 4/4** (all 11 built-in `plugins/*` `P0` manifests, `REPO_MAP.md`, `.lasagna/` bootstrap, and P0 verification).
### Part 4/4 — Built-in `plugins/*` (11), `.lasagna/` Bootstrap, `REPO_MAP.md` & P0 Gate

All 11 plugins implement `contracts.plugin-abi`, use `kind: plugin`, `contract_mode: consumer`, `allowed_layers: [core, assets, tests]`, `layout: dir`, `phase: P0`.

---

#### 1. `plugins/lang-typescript/manifest.yaml`
```yaml
id: lang-typescript
kind: plugin
language: rust
contract_mode: consumer
implements: contracts.plugin-abi
reachability: { discovery: static }
allowed_layers: [core, assets, tests]
layout: dir
phase: P0
owns: [ts-cst-grammar, tsconfig-resolver, tsc-vitest-delegate]
depends_on:
  - { contract_id: contracts.kernel-ir, pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000" }
  - { contract_id: contracts.plugin-abi, pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000" }
quarantined_fakes: {}
phase_anchors: {}
```

#### 2. `plugins/lang-rust/manifest.yaml`
```yaml
id: lang-rust
kind: plugin
language: rust
contract_mode: consumer
implements: contracts.plugin-abi
reachability: { discovery: static }
allowed_layers: [core, assets, tests]
layout: dir
phase: P0
owns: [rust-cst-grammar, cargo-resolver, cargo-delegate]
depends_on:
  - { contract_id: contracts.kernel-ir, pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000" }
  - { contract_id: contracts.plugin-abi, pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000" }
quarantined_fakes: {}
phase_anchors: {}
```

#### 3. `plugins/lang-go/manifest.yaml`
```yaml
id: lang-go
kind: plugin
language: rust
contract_mode: consumer
implements: contracts.plugin-abi
reachability: { discovery: static }
allowed_layers: [core, assets, tests]
layout: dir
phase: P0
owns: [go-cst-grammar, gomod-resolver, govet-delegate]
depends_on:
  - { contract_id: contracts.kernel-ir, pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000" }
  - { contract_id: contracts.plugin-abi, pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000" }
quarantined_fakes: {}
phase_anchors: {}
```

#### 4. `plugins/lang-python/manifest.yaml`
```yaml
id: lang-python
kind: plugin
language: rust
contract_mode: consumer
implements: contracts.plugin-abi
reachability: { discovery: static }
allowed_layers: [core, assets, tests]
layout: dir
phase: P0
owns: [python-cst-grammar, pyproject-resolver, mypy-pytest-delegate]
depends_on:
  - { contract_id: contracts.kernel-ir, pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000" }
  - { contract_id: contracts.plugin-abi, pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000" }
quarantined_fakes: {}
phase_anchors: {}
```

#### 5. `plugins/lifecycle-sdd/manifest.yaml`
```yaml
id: lifecycle-sdd
kind: plugin
language: rust
contract_mode: consumer
implements: contracts.plugin-abi
reachability: { discovery: static }
allowed_layers: [core, assets, tests]
layout: dir
phase: P0
owns: [sdd-5-lifecycle-schema, promote-demote-planner]
depends_on:
  - { contract_id: contracts.kernel-ir, pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000" }
  - { contract_id: contracts.plugin-abi, pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000" }
quarantined_fakes: {}
phase_anchors: {}
```

#### 6. `plugins/rule-topology/manifest.yaml`
```yaml
id: rule-topology
kind: plugin
language: rust
contract_mode: consumer
implements: contracts.plugin-abi
reachability: { discovery: static }
allowed_layers: [core, assets, tests]
layout: dir
phase: P0
owns: [whitelist-topology-engine, three-tier-config-pragma-resolver]
depends_on:
  - { contract_id: contracts.kernel-ir, pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000" }
  - { contract_id: contracts.plugin-abi, pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000" }
quarantined_fakes: {}
phase_anchors: {}
```

#### 7. `plugins/rule-dag-purity/manifest.yaml`
```yaml
id: rule-dag-purity
kind: plugin
language: rust
contract_mode: consumer
implements: contracts.plugin-abi
reachability: { discovery: static }
allowed_layers: [core, assets, tests]
layout: dir
phase: P0
owns: [tarjan-dag-checker, rule-of-three-clones, bfs-reachability-zombies, semantic-contract-diff]
depends_on:
  - { contract_id: contracts.kernel-ir, pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000" }
  - { contract_id: contracts.plugin-abi, pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000" }
quarantined_fakes: {}
phase_anchors: {}
```

#### 8. `plugins/ctx-bpe/manifest.yaml`
```yaml
id: ctx-bpe
kind: plugin
language: rust
contract_mode: consumer
implements: contracts.plugin-abi
reachability: { discovery: static }
allowed_layers: [core, assets, tests]
layout: dir
phase: P0
owns: [tiktoken-bpe-counter, tier-c-cst-stripper, paginated-ctx-packer]
depends_on:
  - { contract_id: contracts.kernel-ir, pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000" }
  - { contract_id: contracts.plugin-abi, pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000" }
quarantined_fakes: {}
phase_anchors: {}
```

#### 9. `plugins/sync-harnesses/manifest.yaml`
```yaml
id: sync-harnesses
kind: plugin
language: rust
contract_mode: consumer
implements: contracts.plugin-abi
reachability: { discovery: static }
allowed_layers: [core, assets, tests]
layout: dir
phase: P0
owns: [agents-md-fenced-injector]
depends_on:
  - { contract_id: contracts.kernel-ir, pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000" }
  - { contract_id: contracts.plugin-abi, pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000" }
quarantined_fakes: {}
phase_anchors: {}
```

#### 10. `plugins/cmd-scaffolder/manifest.yaml`
```yaml
id: cmd-scaffolder
kind: plugin
language: rust
contract_mode: consumer
implements: contracts.plugin-abi
reachability: { discovery: static }
allowed_layers: [core, assets, tests]
layout: dir
phase: P0
owns: [init-2pc-scaffolder, domain-contract-templates, repo-map-generator]
depends_on:
  - { contract_id: contracts.kernel-ir, pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000" }
  - { contract_id: contracts.plugin-abi, pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000" }
quarantined_fakes: {}
phase_anchors: {}
```

#### 11. `plugins/codegen-idl/manifest.yaml`
```yaml
id: codegen-idl
kind: plugin
language: rust
contract_mode: consumer
implements: contracts.plugin-abi
reachability: { discovery: static }
allowed_layers: [core, assets, tests]
layout: dir
phase: P0
owns: [strict-idl-codegen]
depends_on:
  - { contract_id: contracts.kernel-ir, pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000" }
  - { contract_id: contracts.plugin-abi, pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000" }
quarantined_fakes: {}
phase_anchors: {}
```

---

#### 12. `.gitignore`
```gitignore
/target/
.lasagna/cache/
.lasagna/tmp/
.lasagna/quarantine/
.lasagna/reports/
.lasagna/.lock
```

#### 13. `.lasagna/baseline.json`
```json
{
  "schema_version": 1,
  "entries": []
}
```

#### 14. `.lasagna/plugins.idx`
```json
{
  "schema_version": 1,
  "commands": []
}
```

#### 15. `.lasagna/allowed_signers`
```text
# SSH signing keys for `lasagna promote ... --sign` (P1/P4)
# Format: <principal> namespaces="lasagna" <ssh-ed25519 AAAA...>
```

---

#### 16. `REPO_MAP.md`
```markdown
# REPO_MAP.md (Phase: P0 Discovery)

| Unit | Kind | Phase | Mode | Depends On |
|---|---|---|---|---|
| `contracts/kernel-ir` | `contract` | `P0` | `owned` | — |
| `contracts/plugin-abi` | `contract` | `P0` | `owned` | `contracts.kernel-ir` |
| `domains/pipeline` | `kernel` | `P0` | `consumer` | `contracts.kernel-ir`, `contracts.plugin-abi` |
| `domains/plugin-registry` | `kernel` | `P0` | `consumer` | `contracts.kernel-ir`, `contracts.plugin-abi` |
| `domains/sandbox` | `kernel` | `P0` | `consumer` | `contracts.kernel-ir`, `contracts.plugin-abi` |
| `domains/containment` | `kernel` | `P0` | `consumer` | `contracts.kernel-ir`, `contracts.plugin-abi` |
| `apps/cli` | `app` | `P0` | `consumer` | `contracts.kernel-ir`, `contracts.plugin-abi` |
| `apps/mcp-server` | `app` | `P0` | `consumer` | `contracts.kernel-ir`, `contracts.plugin-abi` |
| `platform/cache` | `platform` | `P0` | `consumer` | `contracts.kernel-ir` |
| `platform/telemetry` | `platform` | `P0` | `consumer` | `contracts.kernel-ir` |
| `frontend/web` | `frontend` | `P0` | `consumer` | `contracts.kernel-ir` |
| `infra/runtime` | `infra` | `P0` | `consumer` | — |
| `plugins/*` (11 units) | `plugin` | `P0` | `consumer` | `contracts.kernel-ir`, `contracts.plugin-abi` |
```

---

### P0 Verification & P1 Handoff

Run in repo root:
```bash
git init && git add -A
just check            # runs p0-verify under LASAGNA_RES=min
```

**To enter `P1` (Contracts Wave):**
1. Add your SSH public key to `.lasagna/allowed_signers` (`git config gpg.format ssh` if signing commits too).
2. Promote `contracts/kernel-ir` then `contracts/plugin-abi` to `phase: P1` (record `phase_anchors.P0: <HEAD_sha>`).
3. Uncomment `"contracts/kernel-ir"` and `"contracts/plugin-abi"` in root `Cargo.toml`, add their crate `Cargo.toml` + pure types/traits (`lib.rs`, **zero function bodies**).
4. Run `just build` (uses `--profile min-res`, 1 job, 0 incremental cache, ~300 MB RAM).

**No. Not finished.** 3 real bugs and 1 weak check will bite you as soon as you validate or enter `P1`:

1. **Missing `languages.typescript` (and `go`/`python`) in `lasagna.yaml`:** `frontend/web/manifest.yaml` sets `language: typescript`, and `builtin_enabled` loads all 4 language plugins, but Part 1 only put `rust:` under `languages:`. Snapshot resolution breaks on `frontend/web`.
2. **Bogus `implements: contracts.kernel-ir` on non-plugins:** `§5.3` enforces signature parity on `implements:`. `kernel-ir` is pure data structs, not a plugin trait. Only `plugins/*` implement `contracts.plugin-abi`. Remove `implements:` from `domains/*`, `apps/*`, `platform/*`, `frontend/*`—keep `depends_on` only.
3. **Weak `p0-verify` in `justfile`:** It didn't check:
   - zero code files (`.rs`, `.ts`, etc.) inside units at `P0`
   - hardlinks (`-links +1`) or case-insensitive filename collisions
   - `manifest.yaml` + `phase: P0` across `apps/*`, `plugins/*`, `platform/*`, `frontend/*`, `infra/*`
   - `infra/*` forbidding `AGENT.md`
   - `AGENTS.md` fences (`<!-- lasagna:begin/end -->`) + `## Negative Invariants`
   - YAML anchors/aliases (`&`/`*`) and duplicate `owns` claims
4. **Missing `contracts/*/manifest.yaml` `published_anchor: null`:** Pre-ship mutability (`§3.1` `ContractState`) keys off `published_anchor: null` on contracts. Explicit is safer.

---

### P0 Fix-Up Patch (Apply Before Moving to P1)

#### 1. Add missing profiles to `lasagna.yaml` under `languages:`
```yaml
  typescript:
    token_multiplier: 1.0
    isolation_env: {}
    file_extensions: [".ts", ".tsx"]
    ast_parser: tree-sitter-typescript
    resolver_config: tsconfig.json
    compiler_delegate: ["tsc", "--noEmit", "--pretty", "false"]
    strict_compiler_flags: ["--strict", "--noUnusedLocals", "--noUnusedParameters"]
    test_delegate: ["vitest", "run", "--reporter=json"]
    stub_sentinels: ["throw new NotImplementedError(", "Err(NotImplemented)"]
    untyped_escapes: ["any", "as any"]
    purity_banned_in_core: ["fetch(", "Date.now()", "Math.random()", "process.env", "node:fs", "node:http", "setTimeout(", "eval(", "Function(", "globalThis"]

  go:
    token_multiplier: 1.2
    isolation_env: {}
    file_extensions: [".go"]
    ast_parser: tree-sitter-go
    resolver_config: go.mod
    compiler_delegate: ["go", "vet", "-json", "./..."]
    test_delegate: ["go", "test", "-json", "./..."]
    stub_sentinels: ['panic("not implemented")', "ErrNotImplemented"]
    untyped_escapes: ["interface{}", "any"]
    purity_banned_in_core: ['"net/http"', '"os"', "os.Getenv(", "time.Now()", "rand.", "database/sql", "unsafe.Pointer", "sync/atomic"]

  python:
    token_multiplier: 0.9
    isolation_env: {}
    file_extensions: [".py"]
    ast_parser: tree-sitter-python
    resolver_config: pyproject.toml
    compiler_delegate: ["mypy", "--strict", "--output=json"]
    test_delegate: ["pytest", "--json-report"]
    stub_sentinels: ["raise NotImplementedError"]
    untyped_escapes: ["typing.Any", "Any"]
    purity_banned_in_core: ["requests.", "os.environ", "datetime.now", "random.", "time.sleep", "open(", "eval(", "exec(", "importlib.", "ctypes"]
```

#### 2. Strip `implements:` from non-plugin manifests (`domains/*`, `apps/*`, `platform/*`, `frontend/*`)
```bash
sed -i '/^implements: contracts\.kernel-ir$/d; /^implements: contracts\.plugin-abi$/d' \
  domains/*/manifest.yaml apps/*/manifest.yaml platform/*/manifest.yaml frontend/*/manifest.yaml
```
*(Keep `implements: contracts.plugin-abi` strictly on `plugins/*/manifest.yaml`.)*

#### 3. Add `published_anchor: null` to `contracts/*/manifest.yaml`
Append to both `contracts/kernel-ir/manifest.yaml` and `contracts/plugin-abi/manifest.yaml`:
```yaml
published_anchor: null
```

#### 4. Replace `p0-verify` in `justfile` with the real gate
```just
p0-verify:
    @echo "[P0] Running full P0 topology, hygiene, and control-plane verification..."
    @if find . -maxdepth 6 -not -path './.git*' -type l | grep -q .; then echo "FAIL: symlink detected"; exit 1; fi
    @if find . -maxdepth 6 -not -path './.git*' -type f -links +1 | grep -q .; then echo "FAIL: hardlink detected"; exit 1; fi
    @if find . -maxdepth 6 -not -path './.git*' -name '.gitkeep' | grep -q .; then echo "FAIL: .gitkeep banned"; exit 1; fi
    @if find . -maxdepth 6 -not -path './.git*' -not -path './.lasagna*' -type f -empty | grep -q .; then echo "FAIL: 0-LOC empty file detected"; exit 1; fi
    @if find contracts domains plugins apps platform frontend infra -type f \( -name '*.rs' -o -name '*.ts' -o -name '*.tsx' -o -name '*.go' -o -name '*.py' \) 2>/dev/null | grep -q .; then echo "FAIL: code files forbidden in P0"; exit 1; fi
    @dups=$$(find . -maxdepth 6 -not -path './.git*' -not -path './target*' | tr '[:upper:]' '[:lower:]' | sort | uniq -d); test -z "$$dups" || { echo "FAIL: case collision: $$dups"; exit 1; }
    @grep -q "<!-- lasagna:begin -->" AGENTS.md && grep -q "<!-- lasagna:end -->" AGENTS.md && grep -q "## Negative Invariants" AGENTS.md || { echo "FAIL: AGENTS.md missing fence or Negative Invariants"; exit 1; }
    @for u in contracts/* domains/* plugins/* apps/* platform/* frontend/* infra/*; do \
        test -f "$$u/manifest.yaml" || { echo "FAIL: missing manifest.yaml in $$u"; exit 1; }; \
        grep -qE '^phase:\s*P0\b' "$$u/manifest.yaml" || { echo "FAIL: $$u not at phase: P0"; exit 1; }; \
    done
    @for u in domains/*; do \
        test -f "$$u/AGENT.md" || { echo "FAIL: missing AGENT.md in $$u"; exit 1; }; \
        grep -q "## Negative Invariants" "$$u/AGENT.md" || { echo "FAIL: missing Negative Invariants in $$u/AGENT.md"; exit 1; }; \
        words=$$(wc -w < "$$u/AGENT.md"); test "$$words" -le 450 || { echo "FAIL: $$u/AGENT.md likely >600 BPE ($$words words)"; exit 1; }; \
    done
    @for u in contracts/* infra/*; do \
        ! test -f "$$u/AGENT.md" || { echo "FAIL: $$u forbids AGENT.md"; exit 1; }; \
    done
    @if grep -rnE '(^|\s)[&*][a-zA-Z0-9_-]+' lasagna.yaml lasagna.lock contracts/*/manifest.yaml domains/*/manifest.yaml plugins/*/manifest.yaml apps/*/manifest.yaml platform/*/manifest.yaml frontend/*/manifest.yaml infra/*/manifest.yaml; then \
        echo "FAIL: YAML anchors/aliases banned"; exit 1; \
    fi
    @echo "[P0] PASS — all 23 units clean (RES={{LASAGNA_RES}})"
```

---

Apply those 4 patches and run `just p0-verify`. **Once it prints `[P0] PASS — all 23 units clean`, P0 is genuinely done.** Ready for `P1` (`contracts/kernel-ir` + `contracts/plugin-abi`) whenever you say so.

**P0 itself is done—with 1 small allowlist gap (`docs/**`) and 1 chicken-and-egg trap that will blow up the second you start `P1`.**

### 1. Final P0 Check
- **All 23 units** (`2 contracts`, `4 domains`, `2 apps`, `2 platform`, `1 frontend`, `1 infra`, `11 plugins`) have valid `P0` `manifest.yaml`s, zero code, zero `0-LOC` files, and `AGENT.md` + `## Negative Invariants` where required.
- **One `lasagna.yaml` fix:** Add `"docs/**"` under `topology.root_allowlist` if you keep `lasagna.whitepaper.md` and `lasagna-cli.architecture.md` in `docs/`.
- **Note for `P1` (`contracts/kernel-ir`):** When you define `DomainManifest` in Rust, include `pub kind: UnitKind` and `pub published_anchor: Option<String>` (`#[serde(default)]`) so `deny_unknown_fields` accepts the P0 manifests cleanly.

---

### 2. The Chicken-and-Egg Trap in Your Current `justfile` / `ci.yml`
Look at what happens tomorrow when you move `contracts/kernel-ir` to `P1`:
- `apps/cli` doesn't exist yet, so `lasagna` binary doesn't exist.
- `just check` falls back to `just p0-verify`.
- `p0-verify` hardcodes `phase: P0` and **bans all `.rs` files**—so `P1` immediately fails CI until `P2` finishes `apps/cli`.

**Fix:** Replace `p0-verify` with a phase-aware `bootstrap-verify` + `dag-guard` that bridges `P0 → P1 → early P2`, then flips cleanly to the real `lasagna` binary once `apps/cli` compiles.

#### Replace `p0-verify` & `check` in `justfile`:
```just
# Phase-aware L1/L3 guardrail until `apps/cli` produces the `lasagna` binary
bootstrap-verify:
    @echo "[bootstrap] Checking topology, control files, and phase-scoped code rules..."
    @if find . -maxdepth 6 -not -path './.git*' -type l | grep -q .; then echo "FAIL: symlink detected"; exit 1; fi
    @if find . -maxdepth 6 -not -path './.git*' -type f -links +1 | grep -q .; then echo "FAIL: hardlink detected"; exit 1; fi
    @if find . -maxdepth 6 -not -path './.git*' -name '.gitkeep' | grep -q .; then echo "FAIL: .gitkeep banned"; exit 1; fi
    @if find . -maxdepth 6 -not -path './.git*' -not -path './.lasagna*' -type f -empty | grep -q .; then echo "FAIL: 0-LOC empty file detected"; exit 1; fi
    @dups=$$(find . -maxdepth 6 -not -path './.git*' -not -path './target*' | tr '[:upper:]' '[:lower:]' | sort | uniq -d); test -z "$$dups" || { echo "FAIL: case collision: $$dups"; exit 1; }
    @grep -q "<!-- lasagna:begin -->" AGENTS.md && grep -q "<!-- lasagna:end -->" AGENTS.md && grep -q "## Negative Invariants" AGENTS.md || { echo "FAIL: AGENTS.md missing fence or Negative Invariants"; exit 1; }
    @for u in contracts/* domains/* plugins/* apps/* platform/* frontend/* infra/*; do \
        test -f "$$u/manifest.yaml" || { echo "FAIL: missing manifest.yaml in $$u"; exit 1; }; \
        phase=$$(awk '/^phase:/{print $$2}' "$$u/manifest.yaml"); \
        test -n "$$phase" || { echo "FAIL: missing phase in $$u/manifest.yaml"; exit 1; }; \
        if [ "$$phase" = "P0" ] && find "$$u" -type f \( -name '*.rs' -o -name '*.ts' -o -name '*.tsx' -o -name '*.go' -o -name '*.py' \) | grep -q .; then \
            echo "FAIL: $$u is P0 but contains code files"; exit 1; \
        fi; \
    done
    @for u in domains/*; do \
        test -f "$$u/AGENT.md" || { echo "FAIL: missing AGENT.md in $$u"; exit 1; }; \
        grep -q "## Negative Invariants" "$$u/AGENT.md" || { echo "FAIL: missing Negative Invariants in $$u/AGENT.md"; exit 1; }; \
        words=$$(wc -w < "$$u/AGENT.md"); test "$$words" -le 450 || { echo "FAIL: $$u/AGENT.md likely >600 BPE ($$words words)"; exit 1; }; \
    done
    @for u in contracts/* infra/*; do \
        ! test -f "$$u/AGENT.md" || { echo "FAIL: $$u forbids AGENT.md"; exit 1; }; \
    done
    @if grep -rnE '(^|\s)[&*][a-zA-Z0-9_-]+' lasagna.yaml lasagna.lock contracts/*/manifest.yaml domains/*/manifest.yaml plugins/*/manifest.yaml apps/*/manifest.yaml platform/*/manifest.yaml frontend/*/manifest.yaml infra/*/manifest.yaml; then \
        echo "FAIL: YAML anchors/aliases banned"; exit 1; \
    fi
    @echo "[bootstrap] PASS (RES={{LASAGNA_RES}})"

# Mechanical DAG check via Cargo before `rule-dag-purity` exists
dag-guard:
    @for f in domains/*/Cargo.toml plugins/*/Cargo.toml; do \
        [ -f "$$f" ] || continue; \
        if grep -qE '(domains/|plugins/)' "$$f"; then \
            echo "FAIL: illegal cross-domain/plugin dep in $$f"; exit 1; \
        fi; \
    done
    @echo "[dag-guard] PASS"

check scope="global":
    @just bootstrap-verify
    @just dag-guard
    @if [ -x ./target/{{cargo_profile}}/lasagna ] || command -v lasagna >/dev/null 2>&1; then \
        LASAGNA_BIN=$$(command -v lasagna || echo "./target/{{cargo_profile}}/lasagna"); \
        $$LASAGNA_BIN check --scope {{scope}} --strict; \
    fi
```

#### Update `.github/workflows/ci.yml` steps:
```yaml
      - name: Bootstrap Topology & DAG Gate
        run: |
          just bootstrap-verify
          just dag-guard
```
And once `apps/cli` builds its seed binary (`P2` milestone):
1. Build `lasagna` from `main` (cached artifact) → run `main`'s `lasagna check --strict` against the PR (prevents PR from weakening its own checker).
2. Build `HEAD`'s `lasagna` → run `HEAD`'s `lasagna check --strict` against `HEAD` (proves new binary works).

---

### Summary
- **P0 finished?** Yes—add `"docs/**"` to `lasagna.yaml` + swap in `bootstrap-verify`/`dag-guard` above, run `just check`, commit.
- **Chicken-egg solved?**
  1. `P0 → P1 → early P2`: `bootstrap-verify` + `dag-guard` + `rustc` private modules (`core/`, `ports/`) enforce boundaries.
  2. `P2 Seed`: Implement only the minimum 11 crates (`contracts/*`, `domains/*`, `platform/*`, `rule-topology`, `rule-dag-purity`, `lifecycle-sdd`, `lang-rust`, `apps/cli`) to produce the `lasagna` binary.
  3. `P2+ → P4`: Build the remaining 12 crates under live `lasagna check` + `lasagna ctx` + `main`-vs-`HEAD` CI verification.

Ready to start **`P1`** (`contracts/kernel-ir` + `contracts/plugin-abi`)?